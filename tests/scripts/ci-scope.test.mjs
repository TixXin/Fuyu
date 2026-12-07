import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  classifyCiScope,
  evaluateCheckGate,
  formatGithubOutputs,
  fullCiScope,
  isDocsOnlyFile,
  isRegressionInput,
  isRustInput,
  normalizeChangedFiles,
} from "../../scripts/ci/scope.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const CI_YML = path.join(ROOT, ".github/workflows/ci.yml");
const SCOPE_SCRIPT = path.join(ROOT, "scripts/ci/scope.mjs");

const DOCS_ONLY = { docs: true, frontend: false, regression: false, rust: false };
const FRONTEND_ONLY = { docs: false, frontend: true, regression: false, rust: false };
const FRONTEND_REG = { docs: false, frontend: true, regression: true, rust: false };
const FRONTEND_RUST = { docs: false, frontend: true, regression: false, rust: true };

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
    MAC_VERIFIED: String(macVerified),
    DOCS: results.docs,
    FRONTEND: results.frontend,
    REGRESSION: results.regression,
    RUST: results.rust,
    RUST_MACOS: results.rustMacos,
  };
}

test("docs/, *.md, and docs/tasks/ PRs run only the lightweight docs job", () => {
  const cases = [
    ["README.md"],
    ["AGENTS.md", "src/AGENTS.md", "src-tauri/AGENTS.md"],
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
    ["tests/unit/recording-trim.test.mjs", "docs/tasks/C/C229.md"],
    ["bot/src/index.ts"],
  ];
  for (const files of cases) {
    assert.deepEqual(classifyCiScope(files, { event: "pull_request" }), FRONTEND_ONLY, JSON.stringify(files));
  }
});

test("frontend UI changes run frontend and regression while skipping rust and rust-macos", () => {
  const cases = [
    ["src/windows/island/Island.css"],
    ["src/features/peripheral-battery/api.ts", "tests/regression/settings.tsx"],
    ["packages/plugin-base/src/host/index.ts"],
    ["package.json", "pnpm-lock.yaml"],
    ["scripts/run-regression.mjs"],
    ["vite.config.ts"],
  ];
  for (const files of cases) {
    assert.deepEqual(classifyCiScope(files, { event: "pull_request" }), FRONTEND_REG, JSON.stringify(files));
  }
});

test("Rust inputs and include_str!/include_bytes! files trigger rust jobs accurately", () => {
  const full = fullCiScope();
  for (const file of [
    "src-tauri/src/recording/delivery.rs",
    "rust-toolchain.toml",
    "scripts/ci/windows-release-smoke.ps1",
    "packages/vscode-extension/README.md",
    "src-tauri/crates/plugin-base/tests/app_handle.md",
  ]) {
    assert.deepEqual(classifyCiScope([file], { event: "pull_request" }), FRONTEND_RUST, file);
  }
  for (const file of [
    "src/features/builtins.json",
    "packages/plugin-base/src/client/shims/ui.js",
    "plugins/v3/official/weather/manifest.json",
  ]) {
    assert.deepEqual(classifyCiScope([file], { event: "pull_request" }), full, file);
  }
  assert.equal(isRustInput("src-tauri/AGENTS.md"), false);
  assert.equal(isDocsOnlyFile("src-tauri/AGENTS.md"), true);
  assert.equal(isRegressionInput("src/AGENTS.md"), false);
});

test("push events, CI workflow edits, empty lists, and API truncation caps fall back to full CI", () => {
  const full = fullCiScope();
  assert.deepEqual(classifyCiScope(["README.md"], { event: "push" }), full);
  assert.deepEqual(classifyCiScope(["docs/tasks/F/F78.md"], { event: "workflow_dispatch" }), full);
  assert.deepEqual(classifyCiScope([], { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope(null, { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope([".github/workflows/ci.yml"], { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope(["scripts/ci/scope.mjs"], { event: "pull_request" }), full);

  const manyDocs = Array.from({ length: 300 }, (_, i) => `docs/file-${i}.md`);
  assert.deepEqual(classifyCiScope(manyDocs, { event: "pull_request" }), DOCS_ONLY);
  assert.deepEqual(classifyCiScope(manyDocs, { event: "merge_group" }), full);
  assert.deepEqual(classifyCiScope(["docs/tasks/F/F78.md"], { event: "merge_group" }), DOCS_ONLY);

  const hugePr = Array.from({ length: 3000 }, (_, i) => `docs/file-${i}.md`);
  assert.deepEqual(classifyCiScope(hugePr, { event: "pull_request" }), full);
  assert.deepEqual(normalizeChangedFiles([" ./docs\\a.md ", "", "docs/a.md"]), ["docs/a.md"]);
});

test("scope CLI writes GitHub Actions key=value outputs from a changed-files list", () => {
  const tmp = mkdtempSync(path.join(os.tmpdir(), "fuyu-ci-scope-"));
  try {
    const fileList = path.join(tmp, "changed.txt");
    writeFileSync(fileList, "docs/tasks/F/F78.md\nREADME.md\n", "utf8");
    const docsRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "pull_request", "--files", fileList], {
      encoding: "utf8",
    });
    assert.equal(docsRun.status, 0, docsRun.stderr);
    assert.equal(docsRun.stdout.trim(), formatGithubOutputs(DOCS_ONLY));

    const pushRun = spawnSync(process.execPath, [SCOPE_SCRIPT, "--event", "push", "--files", fileList], {
      encoding: "utf8",
    });
    assert.equal(pushRun.status, 0, pushRun.stderr);
    assert.equal(pushRun.stdout.trim(), formatGithubOutputs(fullCiScope()));
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("evaluateCheckGate enforces required jobs and allows skipped jobs when scoped out", () => {
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ docs: "success" })), true);
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ docs: "failure" })), false);
  assert.equal(evaluateCheckGate(DOCS_ONLY, jobResults({ scope: "failure" })), false);
  assert.equal(evaluateCheckGate(FRONTEND_REG, jobResults({ frontend: "success", regression: "success" })), true);
  assert.equal(evaluateCheckGate(FRONTEND_REG, jobResults({ frontend: "success", regression: "failure" })), false);
  assert.equal(evaluateCheckGate(FRONTEND_RUST, jobResults({ frontend: "success", rust: "success" })), false);
  assert.equal(
    evaluateCheckGate(FRONTEND_RUST, jobResults({ frontend: "success", rust: "success" }), { macVerified: true }),
    true,
  );
});

test("ci.yml wires scope outputs to all jobs and check gate bash script matches every scenario", () => {
  const yml = readFileSync(CI_YML, "utf8").replace(/\r\n/g, "\n");
  assert.match(yml, /docs:\s*\$\{\{\s*steps\.scope\.outputs\.docs\s*\}\}/);
  assert.match(yml, /frontend:\s*\$\{\{\s*steps\.scope\.outputs\.frontend\s*\}\}/);
  assert.match(yml, /regression:\s*\$\{\{\s*steps\.scope\.outputs\.regression\s*\}\}/);
  assert.match(yml, /rust:\s*\$\{\{\s*steps\.scope\.outputs\.rust\s*\}\}/);
  assert.match(yml, /node scripts\/ci\/scope\.mjs --event "\$EVENT" --files "\$changed"/);
  assert.match(yml, /node scripts\/check-doc-links\.mjs/);
  assert.match(yml, /\n  frontend:\n    needs: scope\n    if: needs\.scope\.outputs\.frontend == 'true'/);
  assert.match(yml, /\n  regression:\n    needs: scope\n    if: needs\.scope\.outputs\.regression == 'true'/);
  assert.match(yml, /\n  rust:\n    needs: scope\n    if: needs\.scope\.outputs\.rust == 'true'/);
  assert.match(
    yml,
    /\n  rust-macos:\n    needs: scope\n    if: needs\.scope\.outputs\.rust == 'true' && !contains\(github\.event\.pull_request\.labels\.\*\.name, 'mac-verified'\)/,
  );
  assert.match(yml, /\n  check:\n    if: always\(\)\n    needs: \[scope, docs, frontend, regression, rust, rust-macos\]/);

  const bash = findBash();
  if (!bash) return;
  const script = extractCheckScript(yml);
  const scenarios = [
    ["docs-only pass", true, gateEnv(DOCS_ONLY, jobResults({ docs: "success" }))],
    ["docs-only fails when docs fails", false, gateEnv(DOCS_ONLY, jobResults({ docs: "failure" }))],
    ["frontend-only passes with skipped rust", true, gateEnv(FRONTEND_REG, jobResults({ frontend: "success", regression: "success" }))],
    ["rust-only fails when rust-macos cancelled", false, gateEnv(FRONTEND_RUST, jobResults({ frontend: "success", rust: "success", rustMacos: "cancelled" }))],
    ["rust-only passes with mac-verified label", true, gateEnv(FRONTEND_RUST, jobResults({ frontend: "success", rust: "success" }), true)],
    ["fails when scope job fails", false, gateEnv(null, jobResults({ scope: "failure" }))],
  ];

  for (const [name, expectZero, env] of scenarios) {
    const res = spawnSync(bash, ["-e", "-c", script], { env: { ...process.env, ...env }, encoding: "utf8" });
    if (expectZero) assert.equal(res.status, 0, `${name}: ${res.stdout}\n${res.stderr}`);
    else assert.notEqual(res.status, 0, `${name} should have failed`);
  }
});
