import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  classifyCiScope,
  evaluateCheckGate,
  formatGithubOutputs,
  fullCiScope,
  hasMacosCfg,
  isDocsOnlyFile,
  isMacosRustInput,
  isMobileInput,
  isRegressionInput,
  isRustInput,
  normalizeChangedFiles,
} from "../../../scripts/ci/scope.mjs";
import { classifyNextScope, formatNextOutputs } from "../../../scripts/ci/next-scope.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const CI_YML = path.join(ROOT, ".github/workflows/ci.yml");
const SCOPE_SCRIPT = path.join(ROOT, "scripts/ci/scope.mjs");

const DOCS_ONLY = { docs: true, frontend: false, regression: false, rust: false, rustMacos: false, mobile: false };
const FRONTEND_ONLY = { docs: false, frontend: true, regression: false, rust: false, rustMacos: false, mobile: false };
const FRONTEND_REG = { docs: false, frontend: true, regression: true, rust: false, rustMacos: false, mobile: false };
const RUST_WIN_ONLY = { docs: false, frontend: true, regression: false, rust: true, rustMacos: false, mobile: false };
const RUST_WITH_MAC = { docs: false, frontend: true, regression: false, rust: true, rustMacos: true, mobile: false };
const MOBILE_ONLY = { docs: false, frontend: true, regression: false, rust: false, rustMacos: false, mobile: true };
const MOBILE_REG = { docs: false, frontend: true, regression: true, rust: false, rustMacos: false, mobile: true };
const FULL_NO_MAC = { docs: false, frontend: true, regression: true, rust: true, rustMacos: false, mobile: false };

const printed = (scope) => `${formatGithubOutputs(scope)}\n${formatNextOutputs(classifyNextScope([], { exists: () => false }))}`;

function findBash() {
  const candidates = process.platform === "win32" ? ["C:\\Program Files\\Git\\bin\\bash.exe", "bash"] : ["bash"];
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["-c", "echo ok"], { encoding: "utf8" });
    if (probe.status === 0 && probe.stdout.trim() === "ok") return candidate;
  }
  return null;
}

function extractCheckScript(yml) {
  const checkStart = yml.indexOf("\n  check:\n");
  assert.notEqual(checkStart, -1);
  const runMatch = yml.slice(checkStart).match(/\n        run: \|\n([\s\S]+)$/);
  assert.ok(runMatch, "expected check job run block in ci.yml");
  return runMatch[1].split("\n").map((line) => line.replace(/^ {10}/, "")).join("\n");
}

function jobResults(overrides = {}) {
  return {
    scope: "success",
    docs: "skipped",
    frontend: "skipped",
    regression: "skipped",
    rust: "skipped",
    rustMacos: "skipped",
    mobile: "skipped",
    ...overrides,
  };
}

function gateEnv(scope, results, macVerified = false) {
  return {
    SCOPE: results.scope,
    RUN_DOCS: scope ? String(scope.docs) : "",
    RUN_FRONTEND: scope ? String(scope.frontend) : "",
    RUN_REGRESSION: scope ? String(scope.regression) : "",
    RUN_RUST: scope ? String(scope.rust) : "",
    RUN_RUST_MACOS: scope ? String(scope.rustMacos) : "",
    RUN_MOBILE: scope ? String(scope.mobile) : "",
    MAC_VERIFIED: String(macVerified),
    DOCS: results.docs,
    FRONTEND: results.frontend,
    REGRESSION: results.regression,
    RUST: results.rust,
    RUST_MACOS: results.rustMacos,
    MOBILE: results.mobile,
  };
}

test("docs/, *.md, and docs/tasks/ PRs run only the lightweight docs job", () => {
  const cases = [
    ["README.md"],
    ["AGENTS.md", "src/desktop/ui/AGENTS.md", "src/desktop/tauri/AGENTS.md"],
    ["docs/tasks/F/F78.md", "docs/tasks/0-archive/D/D160.md"],
    ["docs/architecture/overview.md", "docs/assets/readme/contributors.svg"],
    ["docs/design/mock-preview.html", "docs/research/notes.png"],
    ["./docs\\tasks\\C\\C229.md", "docs/tasks/C/C229.md"],
  ];
  for (const files of cases) {
    assert.deepEqual(classifyCiScope(files, { event: "pull_request" }), DOCS_ONLY, JSON.stringify(files));
  }
});

test("code-checked docs and pure script changes run frontend but skip regression and rust", () => {
  const cases = [
    ["docs/plugins/services-and-slots.md"],
    ["docs/plugins/errors.md"],
    ["docs/plugins/.vitepress/config.mjs"],
    ["docs/assets/community/groups.json"],
    ["docs/assets/readme/island-zh.svg"],
    ["scripts/mq/wait.mjs", "tests/scripts/mq-wait.test.mjs"],
    ["tests/unit/screenshot/recording-trim.test.mjs", "docs/tasks/C/C229.md"],
    ["src/bot/astrbot/astrbot_plugin_fuyu_release/main.py"],
  ];
  for (const files of cases) {
    assert.deepEqual(classifyCiScope(files, { event: "pull_request" }), FRONTEND_ONLY, JSON.stringify(files));
  }
});

test("frontend UI changes run frontend and regression while skipping rust and rust-macos", () => {
  const cases = [
    ["src/desktop/ui/windows/island/Island.css"],
    ["src/desktop/ui/features/peripheral-battery/api.ts", "tests/regression/settings/settings.tsx"],
    ["packages/plugin-base/src/host/index.ts"],
    ["package.json", "pnpm-lock.yaml"],
    ["scripts/regression/run-regression.mjs"],
    ["src/desktop/ui/vite.config.ts"],
  ];
  for (const files of cases) {
    assert.deepEqual(classifyCiScope(files, { event: "pull_request" }), FRONTEND_REG, JSON.stringify(files));
  }
});

test("mobile app and shared mobile protocol changes run the mobile job", () => {
  assert.deepEqual(classifyCiScope(["src/mobile/app/(tabs)/index.tsx"], { event: "pull_request" }), MOBILE_ONLY);
  assert.deepEqual(classifyCiScope(["src/mobile/pnpm-lock.yaml", "docs/tasks/E/E113.6.md"], { event: "pull_request" }), MOBILE_ONLY);
  assert.deepEqual(classifyCiScope(["packages/mobile-client/src/race.mjs"], { event: "pull_request" }), MOBILE_REG);
  assert.equal(isMobileInput("src/mobile-notes.md"), false);
  assert.equal(isMobileInput("packages/mobile-relay/src/relay.mjs"), false);
  assert.equal(isMobileInput("src/desktop/ui/main.tsx"), false);
});

test("rust-macos runs on PRs only for macOS paths, build manifests, crates, or macOS cfg Rust files", () => {
  const plainRs = () => "pub fn add(a: i32, b: i32) -> i32 { a + b }\n";
  const macCfgRs = () => '#[cfg(target_os = "macos")]\npub fn clip() {}\n';
  const notWinRs = () => "#[cfg_attr(not(windows), allow(dead_code))]\nmod pacing;\n";

  for (const file of [
    "src/desktop/tauri/src/win32/video_trim.rs",
    "src/desktop/tauri/src/recording/trim.rs",
    "scripts/ci/windows-release-smoke.ps1",
    "packages/vscode-extension/README.md",
  ]) {
    assert.deepEqual(classifyCiScope([file], { event: "pull_request", readFile: plainRs }), RUST_WIN_ONLY, file);
  }
  assert.deepEqual(
    classifyCiScope(["src/desktop/tauri/src/win32/deleted.rs"], { event: "pull_request", readFile: () => null }),
    RUST_WIN_ONLY,
  );
  assert.deepEqual(
    classifyCiScope(["src/desktop/tauri/src/recording/deleted.rs"], { event: "pull_request", readFile: () => null }),
    RUST_WITH_MAC,
  );
  assert.deepEqual(
    classifyCiScope(["src/desktop/tauri/src/recording/delivery.rs"], { event: "pull_request", readFile: macCfgRs }),
    RUST_WITH_MAC,
  );
  assert.deepEqual(
    classifyCiScope(["src/desktop/tauri/src/recording/mod.rs"], { event: "pull_request", readFile: notWinRs }),
    RUST_WITH_MAC,
  );

  for (const file of [
    "src/desktop/tauri/src/macos/pasteboard.rs",
    "src/desktop/tauri/src/recording/trim_macos.rs",
    "src/desktop/tauri/src/foo_unsupported.rs",
    "src/desktop/tauri/src/foo/unsupported.rs",
    "src/desktop/tauri/crates/plugin-base/src/lib.rs",
    "src/desktop/tauri/crates/plugin-base/tests/app_handle.md",
    "src/desktop/tauri/Cargo.toml",
    "src/desktop/tauri/Cargo.lock",
    "rust-toolchain.toml",
    "src/desktop/tauri/build.rs",
    "src/desktop/tauri/tauri.conf.json",
    "src/desktop/tauri/capabilities/default.json",
  ]) {
    assert.deepEqual(classifyCiScope([file], { event: "pull_request", readFile: plainRs }), RUST_WITH_MAC, file);
  }

  for (const file of [
    "src/desktop/ui/features/builtins.json",
    "packages/plugin-base/src/client/shims/ui.js",
    "packages/plugin-base/test/fixtures/proxy-bypass.json",
    "plugins/v3/official/weather/manifest.json",
  ]) {
    assert.deepEqual(classifyCiScope([file], { event: "pull_request", readFile: plainRs }), FULL_NO_MAC, file);
  }
  assert.equal(hasMacosCfg('#[cfg(target_os = "macos")]'), true);
  assert.equal(hasMacosCfg("#[cfg(windows)]"), false);
  assert.equal(isMacosRustInput("src/desktop/tauri/AGENTS.md", plainRs), false);
  assert.equal(isRustInput("src/desktop/tauri/AGENTS.md"), false);
  assert.equal(isDocsOnlyFile("src/desktop/tauri/AGENTS.md"), true);
  assert.equal(isRegressionInput("src/desktop/ui/AGENTS.md"), false);
});

function compiledIntoRust() {
  const rustDir = path.join(ROOT, "src/desktop/tauri");
  const included = new Set();
  const unread = [];
  const crateRoot = (dir) => (existsSync(path.join(dir, "Cargo.toml")) ? dir : crateRoot(path.dirname(dir)));
  for (const dir of ["src", "crates"]) {
    for (const entry of readdirSync(path.join(rustDir, dir), { recursive: true, withFileTypes: true })) {
      if (!entry.isFile() || !entry.name.endsWith(".rs")) continue;
      const source = readFileSync(path.join(entry.parentPath, entry.name), "utf8");
      for (const [call, target, fromCrate] of source.matchAll(/include_(?:str|bytes)!\(\s*(?:"([^"]+)"|concat!\(\s*env!\("CARGO_MANIFEST_DIR"\),\s*"([^"]+)"|[^)]*)/g)) {
        if (!target && !fromCrate) {
          unread.push(`${entry.name}: ${call}`);
          continue;
        }
        const full = target ? path.resolve(entry.parentPath, target) : path.join(crateRoot(entry.parentPath), fromCrate);
        const file = path.relative(ROOT, full).replaceAll("\\", "/");
        if (!file.startsWith("src/desktop/tauri/")) included.add(file);
      }
    }
  }
  return { included, unread };
}

test("every file outside src/desktop/tauri that Rust compiles in counts as a Rust input", () => {
  const { included, unread } = compiledIntoRust();
  for (const known of [
    "packages/plugin-base/test/fixtures/proxy-bypass.json",
    "packages/vscode-extension/icon.png",
    "src/desktop/ui/assets/sounds/thumb-piano/complete.wav",
    "tests/fixtures/plugin-config-keys.json",
  ]) assert.ok(included.has(known), `the scan missed ${known}`);
  assert.deepEqual(unread, [], "the scan cannot tell which file these compile in");
  assert.deepEqual([...included].filter((file) => !isRustInput(file)).sort(), []);
});

test("push events scope changed files while schedule, workflow_dispatch, CI edits, empty lists, and API caps fall back to full CI", () => {
  const full = fullCiScope();
  const plainRs = () => "pub fn add(a: i32, b: i32) -> i32 { a + b }\n";
  assert.deepEqual(classifyCiScope(["README.md"], { event: "push" }), DOCS_ONLY);
  assert.deepEqual(classifyCiScope(["src/desktop/tauri/src/win32/video_trim.rs"], { event: "push", readFile: plainRs }), RUST_WIN_ONLY);
  assert.deepEqual(classifyCiScope([], { event: "push" }), full);
  assert.deepEqual(classifyCiScope(["docs/tasks/F/F78.md"], { event: "schedule" }), full);
  assert.deepEqual(classifyCiScope(["docs/tasks/F/F78.md"], { event: "workflow_dispatch" }), full);
  assert.deepEqual(classifyCiScope([], { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope(null, { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope([".github/workflows/ci.yml"], { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope(["scripts/ci/scope.mjs"], { event: "pull_request" }), full);

  const manyDocs = Array.from({ length: 300 }, (_, i) => `docs/file-${i}.md`);
  assert.deepEqual(classifyCiScope(manyDocs, { event: "pull_request" }), DOCS_ONLY);
  assert.deepEqual(classifyCiScope(manyDocs, { event: "merge_group" }), full);
  assert.deepEqual(classifyCiScope(manyDocs, { event: "push" }), full);
  assert.deepEqual(classifyCiScope(["docs/tasks/F/F78.md"], { event: "merge_group" }), DOCS_ONLY);

  const hugePr = Array.from({ length: 3000 }, (_, i) => `docs/file-${i}.md`);
  assert.deepEqual(classifyCiScope(hugePr, { event: "pull_request" }), full);
  assert.deepEqual(normalizeChangedFiles([" ./docs\\a.md ", "", "docs/a.md"]), ["docs/a.md"]);
});

test("scope CLI reads changed .rs files from --root and writes GitHub Actions key=value outputs", () => {
  const tmp = mkdtempSync(path.join(os.tmpdir(), "fuyu-ci-scope-"));
  try {
    mkdirSync(path.join(tmp, "src/desktop/tauri/src/demo"), { recursive: true });
    writeFileSync(path.join(tmp, "src/desktop/tauri/src/demo/plain.rs"), "pub fn ok() -> bool { true }\n", "utf8");
    writeFileSync(path.join(tmp, "src/desktop/tauri/src/demo/mac.rs"), '#[cfg(target_os = "macos")]\npub fn mac() {}\n', "utf8");

    const plainList = path.join(tmp, "plain.txt");
    writeFileSync(plainList, "src/desktop/tauri/src/demo/plain.rs\n", "utf8");
    const plainRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "pull_request", "--root", tmp, "--files", plainList], {
      encoding: "utf8",
    });
    assert.equal(plainRun.status, 0, plainRun.stderr);
    assert.equal(plainRun.stdout.trim(), printed(RUST_WIN_ONLY));

    const macList = path.join(tmp, "mac.txt");
    writeFileSync(macList, "src/desktop/tauri/src/demo/mac.rs\n", "utf8");
    const macRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "pull_request", "--root", tmp, "--files", macList], {
      encoding: "utf8",
    });
    assert.equal(macRun.status, 0, macRun.stderr);
    assert.equal(macRun.stdout.trim(), printed(RUST_WITH_MAC));

    const pushRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "push", "--root", tmp, "--files", plainList], {
      encoding: "utf8",
    });
    assert.equal(pushRun.status, 0, pushRun.stderr);
    assert.equal(pushRun.stdout.trim(), printed(RUST_WIN_ONLY));

    const schedRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "schedule", "--root", tmp, "--files", plainList], {
      encoding: "utf8",
    });
    assert.equal(schedRun.status, 0, schedRun.stderr);
    assert.equal(schedRun.stdout.trim(), printed(fullCiScope()));
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("evaluateCheckGate enforces required jobs and allows skipped rust-macos on non-Mac PRs", () => {
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ docs: "success" })), true);
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ docs: "failure" })), false);
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ scope: "failure" })), false);
  assert.equal(evaluateCheckGate(FRONTEND_REG, jobResults({ frontend: "success", regression: "success" })), true);
  assert.equal(evaluateCheckGate(FRONTEND_REG, jobResults({ frontend: "success", regression: "failure" })), false);
  assert.equal(evaluateCheckGate(RUST_WIN_ONLY, jobResults({ frontend: "success", rust: "success" })), true);
  assert.equal(evaluateCheckGate(RUST_WITH_MAC, jobResults({ frontend: "success", rust: "success" })), false);
  assert.equal(
    evaluateCheckGate(RUST_WITH_MAC, jobResults({ frontend: "success", rust: "success" }), { macVerified: true }),
    true,
  );
  assert.equal(evaluateCheckGate(MOBILE_ONLY, jobResults({ frontend: "success", mobile: "success" })), true);
  assert.equal(evaluateCheckGate(MOBILE_ONLY, jobResults({ frontend: "success", mobile: "failure" })), false);
  assert.equal(evaluateCheckGate(MOBILE_ONLY, jobResults({ frontend: "success" })), false);
});

test("ci.yml wires all six scope outputs and check gate bash script matches every scenario", () => {
  const yml = readFileSync(CI_YML, "utf8").replace(/\r\n/g, "\n");
  assert.match(yml, /docs:\s*\$\{\{\s*steps\.scope\.outputs\.docs\s*\}\}/);
  assert.match(yml, /frontend:\s*\$\{\{\s*steps\.scope\.outputs\.frontend\s*\}\}/);
  assert.match(yml, /regression:\s*\$\{\{\s*steps\.scope\.outputs\.regression\s*\}\}/);
  assert.match(yml, /rust:\s*\$\{\{\s*steps\.scope\.outputs\.rust\s*\}\}/);
  assert.match(yml, /rust_macos:\s*\$\{\{\s*steps\.scope\.outputs\.rust_macos\s*\}\}/);
  assert.match(yml, /mobile:\s*\$\{\{\s*steps\.scope\.outputs\.mobile\s*\}\}/);
  assert.match(yml, /branches:\s*\['try\/\*\*'\]/);
  assert.match(yml, /compare\/main\.\.\.\$GITHUB_SHA/);
  assert.match(yml, /schedule:/);
  assert.match(yml, /workflow_dispatch:/);
  assert.match(yml, /node scripts\/ci\/scope\.mjs --event "\$EVENT" --files "\$changed" --ci-patch "\$ci_patch"/);
  assert.match(yml, /node scripts\/check\/check-doc-links\.mjs/);
  assert.match(yml, /\n  frontend:\n    needs: scope\n    if: needs\.scope\.outputs\.frontend == 'true'/);
  assert.match(yml, /\n  regression:\n    needs: scope\n    if: needs\.scope\.outputs\.regression == 'true'/);
  assert.match(yml, /\n  rust:\n    needs: scope\n    if: needs\.scope\.outputs\.rust == 'true'/);
  assert.match(
    yml,
    /\n  rust-macos:\n    needs: scope\n    if: needs\.scope\.outputs\.rust_macos == 'true' && !contains\(github\.event\.pull_request\.labels\.\*\.name, 'mac-verified'\)/,
  );
  assert.match(yml, /\n  mobile:\n    needs: scope\n    if: needs\.scope\.outputs\.mobile == 'true'/);
  assert.match(yml, /cache-dependency-path: src\/mobile\/pnpm-lock\.yaml/);
  assert.match(yml, /\n  check:\n    if: always\(\)\n    needs: \[scope, docs, frontend, regression, rust, rust-macos, mobile, next, next-app, next-app-macos, next-page\]/);

  const bash = findBash();
  if (!bash) return;
  const script = extractCheckScript(yml);
  const scenarios = [
    ["docs-only pass", true, gateEnv(DOCS_ONLY, jobResults({ docs: "success" }))],
    ["docs-only fails when docs fails", false, gateEnv(DOCS_ONLY, jobResults({ docs: "failure" }))],
    ["frontend-only passes with skipped rust", true, gateEnv(FRONTEND_REG, jobResults({ frontend: "success", regression: "success" }))],
    ["windows-only rust passes with skipped rust-macos", true, gateEnv(RUST_WIN_ONLY, jobResults({ frontend: "success", rust: "success" }))],
    ["mac-touching rust fails when rust-macos cancelled", false, gateEnv(RUST_WITH_MAC, jobResults({ frontend: "success", rust: "success", rustMacos: "cancelled" }))],
    ["mac-touching rust passes with mac-verified label", true, gateEnv(RUST_WITH_MAC, jobResults({ frontend: "success", rust: "success" }), true)],
    ["mobile passes when the mobile job passes", true, gateEnv(MOBILE_ONLY, jobResults({ frontend: "success", mobile: "success" }))],
    ["mobile fails when the mobile job fails", false, gateEnv(MOBILE_ONLY, jobResults({ frontend: "success", mobile: "failure" }))],
    ["fails when scope job fails", false, gateEnv(null, jobResults({ scope: "failure" }))],
  ];

  for (const [name, expectZero, env] of scenarios) {
    const res = spawnSync(bash, ["-e", "-c", script], { env: { ...process.env, ...env }, encoding: "utf8" });
    if (expectZero) assert.equal(res.status, 0, `${name}: ${res.stdout}\n${res.stderr}`);
    else assert.notEqual(res.status, 0, `${name} should have failed`);
  }
});
