import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { matchesScanRule, SCAN_TESTS } from "../../../scripts/regression/scan-tests.mjs";
import { argBatches, buildPlan, CLIPPY_ARGS, closure, decodePlan, docChecks, encodePlan, lintGroups, lintable, needsDistSmoke, planIsEmpty, rustFilters, rustIntegrationTests, rustReaders, select, specifiers, tscCommand, tscProjects } from "../../../scripts/regression/test-changed.mjs";

const REPO = path.resolve(import.meta.dirname, "..", "..", "..");

function fixture(files) {
  const root = mkdtempSync(path.join(tmpdir(), "test-changed-"));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    writeFileSync(path.join(root, name), text);
  }
  return root;
}

test("import specifiers cover static, side-effect, dynamic and CSS imports", () => {
  const text = 'import a from "./a";\nimport "./b.css";\nconst c = await import("./c.ts");\nexport { d } from "../d";\n@import "./e.css";';
  assert.deepEqual(specifiers(text), ["./a", "./b.css", "./c.ts", "../d", "./e.css"]);
});

test("a page or test is picked when a file it imports, directly or not, changed", (t) => {
  const root = fixture({
    "tests/regression/a.html": '<script type="module" src="./a.tsx"></script>',
    "tests/regression/a.tsx": 'import { App } from "../../src/App";',
    "tests/regression/b.html": '<script type="module" src="/tests/regression/b.tsx"></script>',
    "tests/regression/b.tsx": 'import "../../src/other.ts";',
    "src/App.tsx": 'import "./App.css";\nimport { x } from "./lib/x";',
    "src/App.css": ".a {}",
    "src/lib/x.ts": "export const x = 1;",
    "src/other.ts": "export {};",
    "tests/unit/x.test.mjs": 'import { x } from "../../src/lib/x.ts";',
    "tests/unit/css.test.mjs": 'const file = "src/App.css";',
    "tests/unit/none.test.mjs": "export {};",
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const unitTests = ["x", "css", "none"].map((name) => path.join(root, "tests", "unit", `${name}.test.mjs`));
  const picked = (changed) => select({ changed, pages: ["a.html?test=1", "b.html"], unitTests, root });
  assert.deepEqual(picked(["src/lib/x.ts"]), { pages: ["a.html?test=1"], tests: ["tests/unit/x.test.mjs"], rust: null });
  assert.deepEqual(picked(["src/App.css"]).tests, ["tests/unit/css.test.mjs"]);
  assert.deepEqual(picked(["src/App.css"]).pages, ["a.html?test=1"]);
  assert.deepEqual(picked(["src/other.ts"]).pages, ["b.html"]);
  assert.deepEqual(picked(["tests/unit/none.test.mjs"]).tests, ["tests/unit/none.test.mjs"]);
  assert.ok(closure(path.join(root, "src", "App.tsx"), root).has("src/lib/x.ts"));
});

test("a test is picked through a workspace package name and through a folder path it reads", (t) => {
  const root = fixture({
    "packages/demo/package.json": JSON.stringify({ name: "@x/demo", exports: { ".": { types: "./src/index.d.mts", default: "./src/index.mjs" }, "./names": "./src/names.mjs" } }),
    "packages/demo/src/index.mjs": 'export * from "./schema.mjs";',
    "packages/demo/src/schema.mjs": "export const schema = {};",
    "packages/demo/src/names.mjs": "export const names = [];",
    "packages/demo/test/schema.test.mjs": 'import { schema } from "@x/demo";',
    "packages/demo/test/names.test.mjs": 'import { names } from "@x/demo/names";',
    "tests/scripts/workflows.test.mjs": 'const dir = path.join(ROOT, ".github/workflows");',
    ".github/workflows/ci.yml": "on: push",
    "plugins/demo/package.json": "{}",
    "tests/unit/plugin/demo.test.mjs": 'const DIR = fileURLToPath(new URL("../../../plugins/demo", import.meta.url));',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const unitTests = ["packages/demo/test/schema.test.mjs", "packages/demo/test/names.test.mjs", "tests/scripts/workflows.test.mjs", "tests/unit/plugin/demo.test.mjs"].map((file) => path.join(root, file));
  const tests = (changed) => select({ changed, pages: [], unitTests, root }).tests;
  assert.deepEqual(tests(["packages/demo/src/schema.mjs"]), ["packages/demo/test/schema.test.mjs"]);
  assert.deepEqual(tests(["packages/demo/src/names.mjs"]), ["packages/demo/test/names.test.mjs"]);
  assert.deepEqual(tests([".github/workflows/ci.yml"]), ["tests/scripts/workflows.test.mjs"]);
  assert.deepEqual(tests([".github/workflows/nested/x.yml", ".github/dependabot.yml"]), []);
  assert.deepEqual(tests(["plugins/demo/package.json"]), ["tests/unit/plugin/demo.test.mjs"]);
  assert.deepEqual(tests(["unit/plugin/package.json"]), []);
});

test("in this repo, workflow and plugin manifest changes pick the tests that read them", () => {
  const unitTests = ["tests/scripts/build/windows-release-smoke.test.mjs", "tests/scripts/mq/ci-timeouts.test.mjs", "packages/plugin-manifest/test/manifest.test.mjs", "tests/unit/plugin/e113-mobile-bridge.test.mjs"].map((file) => path.join(REPO, file));
  const tests = (changed) => select({ changed, pages: [], unitTests, root: REPO }).tests;
  assert.deepEqual(tests([".github/workflows/ci.yml"]), ["tests/scripts/build/windows-release-smoke.test.mjs", "tests/scripts/mq/ci-timeouts.test.mjs"]);
  assert.deepEqual(tests(["packages/plugin-manifest/src/schema.mjs"]), ["packages/plugin-manifest/test/manifest.test.mjs", "tests/unit/plugin/e113-mobile-bridge.test.mjs"]);
  assert.deepEqual(tests(["plugins/v3/official/mobile-bridge/package.json"]), ["tests/unit/plugin/e113-mobile-bridge.test.mjs"]);
});

test("builtins-off runs only the part of the switched-off feature whose files changed, and every part for shared code", (t) => {
  const root = fixture({
    "tests/regression/plugin/builtins-off.html": '<script type="module" src="/tests/regression/plugin/builtins-off.tsx"></script>',
    "tests/regression/plugin/builtins-off.tsx": 'import "../../../src/desktop/ui/windows/island/shell.ts";',
    "src/desktop/ui/windows/island/shell.ts": "export {};",
    "src/desktop/ui/features/timer/plugin/island.tsx": "export {};",
    "src/desktop/ui/features/media/MusicPlayerPanel.tsx": "export {};",
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const pages = ["plugin/builtins-off.html?self", "plugin/builtins-off.html?only=timer", "plugin/builtins-off.html?only=music"];
  const picked = (changed) => select({ changed, pages, unitTests: [], root }).pages;
  assert.deepEqual(picked(["src/desktop/ui/features/timer/plugin/island.tsx"]), ["plugin/builtins-off.html?only=timer"]);
  assert.deepEqual(picked(["src/desktop/ui/features/media/MusicPlayerPanel.tsx"]), ["plugin/builtins-off.html?only=music"]);
  assert.deepEqual(picked(["src/desktop/ui/windows/island/shell.ts"]), pages);
  assert.deepEqual(picked(["tests/regression/plugin/builtins-off.html"]), pages);
  assert.deepEqual(picked(["src/elsewhere.ts"]), []);
});

test("Rust changes run the tests of the touched modules, anything else runs the whole lib", () => {
  assert.equal(rustFilters(["src/a.ts"]), null);
  assert.deepEqual(rustFilters(["src/desktop/tauri/src/island/geometry.rs", "src/desktop/tauri/src/island/tests.rs", "src/desktop/tauri/src/tray.rs"]), ["island::", "tray::"]);
  assert.deepEqual(rustFilters(["src/desktop/tauri/src/lib.rs"]), []);
  assert.deepEqual(rustFilters(["src/desktop/tauri/Cargo.toml"]), []);
});

test("a module moved into a crate runs the same module name across the whole workspace, test files included", () => {
  const kernel = "src/desktop/tauri/crates/fuyu-kernel";
  assert.deepEqual(rustFilters([`${kernel}/src/todos/store.rs`, `${kernel}/src/outlet_tests.rs`]), ["outlet::", "todos::"]);
  assert.deepEqual(rustFilters([`${kernel}/src/agent_status/cost/prices.rs`, "src/desktop/tauri/src/tray.rs"]), ["agent_status::", "tray::"]);
  assert.deepEqual(rustFilters([`${kernel}/src/lib.rs`]), []);
  assert.deepEqual(rustFilters([`${kernel}/Cargo.toml`]), []);
  assert.deepEqual(rustFilters([`${kernel}/src/agent_status/hooks/fuyu-agent-status.sh`]), []);
  assert.deepEqual(rustFilters([`${kernel}/tests/headless_todos.rs`]), []);
});

test("crate integration tests run when they changed, when their crate's lib or manifest changed, or when they name the changed module", (t) => {
  const kernel = "src/desktop/tauri/crates/fuyu-kernel";
  const root = fixture({
    "src/desktop/tauri/Cargo.toml": '[workspace]\nmembers = [".", "crates/fuyu-kernel", "crates/fuyu-base"]\n',
    [`${kernel}/tests/headless_todos.rs`]: "use fuyu_kernel::todos::TodoService;",
    [`${kernel}/tests/headless_sync.rs`]: "use fuyu_kernel::sync::Clock;",
    [`${kernel}/tests/fixtures/a.json`]: "{}",
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const run = (changed) => rustIntegrationTests(changed, rustFilters(changed), root);
  assert.deepEqual(run([`${kernel}/src/todos/store.rs`]), ["headless_todos"]);
  assert.deepEqual(run([`${kernel}/src/todos/store.rs`, `${kernel}/src/sync/clock.rs`]), ["headless_sync", "headless_todos"]);
  assert.deepEqual(run([`${kernel}/tests/headless_sync.rs`]), ["headless_sync"]);
  assert.deepEqual(run([`${kernel}/src/lib.rs`]), ["headless_sync", "headless_todos"]);
  assert.deepEqual(run([`${kernel}/Cargo.toml`]), ["headless_sync", "headless_todos"]);
  assert.deepEqual(run([`${kernel}/tests/fixtures/a.json`]), ["headless_sync", "headless_todos"]);
  assert.deepEqual(run(["src/desktop/tauri/src/tray.rs"]), []);
  assert.deepEqual(run(["src/desktop/ui/a.tsx"]), []);
});

test("a file a crate include_str!s from outside src/desktop/tauri runs that crate's module tests", (t) => {
  const kernel = "src/desktop/tauri/crates/fuyu-kernel";
  const root = fixture({
    "src/desktop/tauri/Cargo.toml": '[workspace]\nmembers = [".", "crates/fuyu-kernel"]\n',
    "src/desktop/ui/features/builtins.json": "[]",
    "packages/plugin-base/src/client/shims/react.js": "",
    [`${kernel}/src/builtins/mod.rs`]: 'const CATALOG: &str = include_str!("../../../../../ui/features/builtins.json");',
    [`${kernel}/src/plugin_kernel/protocol.rs`]: 'include_str!("../../../../../../../packages/plugin-base/src/client/shims/react.js")',
    [`${kernel}/src/plugin_kernel/restricted_tests.rs`]: 'PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../..")',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const readers = rustReaders(root);
  assert.deepEqual(rustFilters(["src/desktop/ui/features/builtins.json"], readers), ["builtins::"]);
  assert.deepEqual(rustFilters(["packages/plugin-base/src/client/shims/react.js"], readers), ["plugin_kernel::"]);
  assert.deepEqual(rustFilters([`${kernel}/src/todos/store.rs`], readers), ["todos::"], "a test that climbs to the repo root does not make every file belong to its module");
});

test("a data file outside src/desktop/tauri runs the tests of the Rust modules that read it", (t) => {
  const root = fixture({
    "src/desktop/ui/features/builtins.json": "[]",
    "src/desktop/ui/features/timer/island.tsx": "export {};",
    "packages/generated/rust.mjs": "export {};",
    "src/desktop/tauri/tauri.conf.json": "{}",
    "src/desktop/tauri/src/plugin_kernel/builtins.rs": 'const CATALOG: &str = include_str!("../../../ui/features/builtins.json");',
    "src/desktop/tauri/src/plugin_kernel/mod.rs": 'fn dir() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/features") }',
    "src/desktop/tauri/src/plugin_kernel/tests.rs": 'const GENERATED: &str = "../../../packages/generated";\nconst CONF: &str = include_str!("../../tauri.conf.json");',
    "src/desktop/tauri/src/pets/tests.rs": 'assert!(reject("../x.webp"));',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const readers = rustReaders(root);
  const rust = (changed) => select({ changed, pages: [], unitTests: [], root, readers }).rust;
  assert.deepEqual(rust(["src/desktop/ui/features/builtins.json"]), ["plugin_kernel::"]);
  assert.deepEqual(rust(["packages/generated/rust.mjs"]), ["plugin_kernel::"]);
  assert.equal(rust(["src/desktop/ui/features/timer/island.tsx"]), null);
  assert.deepEqual(rust(["src/desktop/ui/features/builtins.json", "src/desktop/tauri/src/pets/mod.rs"]), ["pets::", "plugin_kernel::"]);
  assert.deepEqual(rust(["src/desktop/ui/features/builtins.json", "src/desktop/tauri/tauri.conf.json"]), []);
});

test("in this repo, changing builtins.json runs the plugin_kernel tests (0.3.12 slipped past test:changed)", () => {
  assert.deepEqual(rustFilters(["src/desktop/ui/features/builtins.json"], rustReaders(REPO)), ["builtins::", "plugin_kernel::"]);
  assert.deepEqual(rustFilters(["packages/vscode-extension/package.json"], rustReaders(REPO)), ["agent_status::"]);
  assert.ok(rustFilters(["packages/plugin-base/src/client/shims/ui.js"], rustReaders(REPO)).includes("plugin_kernel::"));
  for (const [file, unitTest, rust] of [
    ["packages/plugin-base/test/fixtures/proxy-bypass.json", "packages/plugin-base/test/proxy.test.mjs", "system::"],
    ["packages/plugin-base/test/fixtures/switch-recovery.json", "packages/plugin-base/test/switch-recovery.test.mjs", "builtins::"],
  ]) {
    const picked = select({ changed: [file], pages: [], unitTests: [path.join(REPO, unitTest)], root: REPO, readers: rustReaders(REPO) });
    assert.deepEqual(picked.tests, [unitTest], file);
    assert.deepEqual(picked.rust, [rust], file);
  }
  const everyRust = SCAN_TESTS.find(({ test: name }) => name === "tests/scripts/mq/ci-scope.test.mjs");
  assert.ok(everyRust && matchesScanRule("src/desktop/tauri/crates/fuyu-kernel/src/builtins/recovery_tests.rs", everyRust));
});

test("ESLint gets the changed scripts that still exist, not Rust, styles or deleted files", () => {
  const exists = (file) => !file.endsWith("gone.ts");
  assert.deepEqual(
    lintable(["src/desktop/ui/features/agent-status/useFullscreenAgentAlerts.ts", "scripts/mq/wait.mjs", "src/a.css", "src/desktop/tauri/src/lib.rs", "src/desktop/tauri/scripts/x.mjs", "src/gone.ts", "docs/x.md"], exists),
    ["src/desktop/ui/features/agent-status/useFullscreenAgentAlerts.ts", "scripts/mq/wait.mjs"],
  );
});

test("a plugin with its own ESLint config is linted from its folder, so two configs never meet in one run", () => {
  const configs = new Set([path.join("R", "plugins/v3/official/file-search", "eslint.config.mjs")]);
  const groups = lintGroups(
    ["src/a.ts", "plugins/v3/official/file-search/src/host.ts", "scripts/x.mjs", "plugins\\v3\\official\\file-search\\src\\deep\\b.tsx", "plugins/v3/official/other/src/c.ts"],
    (file) => configs.has(file),
    "R",
  );
  assert.deepEqual([...groups], [
    ["", ["src/a.ts", "scripts/x.mjs", "plugins/v3/official/other/src/c.ts"]],
    ["plugins/v3/official/file-search", ["src/host.ts", "src/deep/b.tsx"]],
  ]);
});

test("the run plan sent to the remote runner survives a Windows shell as one argument", () => {
  const plan = { lint: [["packages/plugin-base", ["src/a b.ts"]], ["", ["scripts/x.mjs"]]], tests: ["tests/unit/岛屿.test.mjs"], pages: ["settings.html?builtins=off&x=%PATH%"], rust: ["agent_status::"] };
  const encoded = encodePlan(plan);
  assert.match(encoded, /^[A-Za-z0-9_-]+$/, "no space, quote, % or & for cmd.exe to split or expand");
  assert.deepEqual(decodePlan(encoded), plan);
  assert.equal(planIsEmpty({ lint: [], tests: [], pages: [], rust: null }), true);
  assert.equal(planIsEmpty({ lint: [], tests: [], pages: [], rust: [] }), false, "an empty Rust filter list means the whole lib");
});

test("a changed .ts or .tsx type-checks its project, and the tests project when a regression page imports it", () => {
  assert.deepEqual(tscProjects(["docs/a.md", "scripts/x.mjs", "src/desktop/tauri/src/lib.rs"]), []);
  assert.deepEqual(tscProjects(["src/desktop/ui/components/IslandHeader.tsx"]), ["src/desktop/ui"]);
  assert.deepEqual(tscProjects(["src/desktop/ui/api.ts"], true), ["src/desktop/ui", "tests/tsconfig.json"]);
  assert.deepEqual(tscProjects(["tests/regression/agent/agent-sessions-interact.tsx"]), ["tests/tsconfig.json"]);
  assert.deepEqual(tscProjects(["packages/plugin-base/src/index.d.mts", "packages/plugin-base/src/index.mjs"]), ["packages/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/desktop/ui/features/builtins.json", "tests/tsconfig.json"], true), ["src/desktop/ui", "tests/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/mobile/src/ui/agents.ts"]), ["src/mobile/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/mobile/app/session.tsx"]), ["src/mobile/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/mobile/app.config.ts"]), ["src/mobile/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/mobile/tsconfig.json"]), ["src/mobile/tsconfig.json"]);
  assert.deepEqual(tscProjects(["src/mobile/README.md"]), []);
  assert.deepEqual(tscProjects(["packages/mobile-client/src/agentNames.mjs"]), ["src/mobile/tsconfig.json"]);
  assert.deepEqual(tscCommand("src/mobile/tsconfig.json").args, ["--dir", "src/mobile", "typecheck"]);
  assert.deepEqual(tscCommand("src/desktop/ui").args, ["exec", "tsc", "-p", "src/desktop/ui", "--noEmit"]);
});

test("the plan adds the line-limit check, tsc and clippy, and none of them alone leaves it empty", () => {
  const plan = (changed, rust = null, importPages = []) => buildPlan({ changed, linted: [], tests: [], pages: [], rust, importPages });
  assert.deepEqual(plan([".gitignore"]), { rustTests: [], docs: [], size: [], lint: [], tsc: [], tests: [], pages: [], rust: null, clippy: false });
  assert.equal(planIsEmpty(plan([".gitignore"])), true);
  assert.equal(planIsEmpty({ ...plan([".gitignore"]), rustTests: ["headless_todos"] }), false);
  const ui = plan(["src/desktop/ui/components/IslandHeader.tsx"], null, ["island.html"]);
  assert.deepEqual(ui.size, ["src/desktop/ui/components/IslandHeader.tsx"]);
  assert.deepEqual(ui.tsc, ["src/desktop/ui", "tests/tsconfig.json"]);
  assert.equal(ui.clippy, false);
  const rust = plan(["src/desktop/tauri/src/agent_status/mod.rs"], ["agent_status::"]);
  assert.equal(rust.clippy, true);
  assert.deepEqual(rust.size, ["src/desktop/tauri/src/agent_status/mod.rs"]);
  assert.equal(plan(["src/desktop/ui/features/builtins.json"], ["plugin_kernel::"]).clippy, true, "a file include_str! reads into Rust counts as a Rust change");
  assert.equal(planIsEmpty({ size: ["scripts/check/file-size-allowlist.json"], lint: [], tsc: [], tests: [], pages: [], rust: null, clippy: false }), false);
  assert.equal(planIsEmpty({ size: [], lint: [], tsc: ["tests/tsconfig.json"], tests: [], pages: [], rust: null, clippy: false }), false);
  assert.equal(planIsEmpty({ size: [], lint: [], tsc: [], tests: [], pages: [], rust: null, clippy: true }), false);
});

test("a doc, a task file or a file that went away runs the doc checks; other edits do not", () => {
  const exists = (file) => !file.endsWith("moved.rs");
  assert.equal(docChecks(["docs/tasks/E/E36.md"], exists).length, 4);
  assert.equal(docChecks([".claude/skills/fuyu-land/SKILL.md"], exists).length, 4);
  assert.equal(docChecks(["src/desktop/tauri/src/moved.rs"], exists).length, 4);
  assert.deepEqual(docChecks(["src/desktop/tauri/src/lib.rs", "package.json"], exists), []);
  assert.equal(planIsEmpty(buildPlan({ changed: ["docs/a.md"], linted: [], tests: [], pages: [], rust: null })), false);
});

test("clippy runs with the same targets and deny-warnings flags as the CI rust job", () => {
  const ci = readFileSync(path.join(REPO, ".github", "workflows", "ci.yml"), "utf8").replace(/\r/g, "");
  assert.ok(ci.includes(`run: ${CLIPPY_ARGS.join(" ")}`), "ci.yml runs the clippy command test:changed runs");
});

test("a long file list is split so no command line passes the Windows limit, and every file stays in order", () => {
  const files = Array.from({ length: 200 }, (_, index) => `src/desktop/ui/features/some-feature/settings/Page${index}.tsx`);
  const batches = argBatches(files);
  assert.ok(batches.length > 1);
  assert.ok(batches.every((batch) => batch.length > 0 && batch.join(" ").length < 8000));
  assert.deepEqual(batches.flat(), files);
  assert.deepEqual(argBatches([]), []);
  assert.deepEqual(argBatches(["a-very-long-name.ts", "b.ts"], 5), [["a-very-long-name.ts"], ["b.ts"]]);
});

test("in this repo, adding an unimported file in a scanned directory picks the directory-scan tests", () => {
  const mobileTests = [
    "tests/unit/mobile/mobile-layout-a11y.test.mjs",
    "tests/unit/mobile/mobile-screen-reader.test.mjs",
    "tests/unit/mobile/mobile-platform-imports.test.mjs",
    "tests/unit/mobile/mobile-biometric-approval.test.mjs",
  ].map((file) => path.join(REPO, file));
  const pickedMobileUi = select({ changed: ["src/mobile/src/ui/session/NewAttachmentChip.tsx"], pages: [], unitTests: mobileTests, root: REPO }).tests;
  assert.deepEqual(pickedMobileUi, [
    "tests/unit/mobile/mobile-layout-a11y.test.mjs",
    "tests/unit/mobile/mobile-screen-reader.test.mjs",
    "tests/unit/mobile/mobile-platform-imports.test.mjs",
    "tests/unit/mobile/mobile-biometric-approval.test.mjs",
  ]);
  const pickedMobileCore = select({ changed: ["src/mobile/src/core/newHelper.ts"], pages: [], unitTests: mobileTests, root: REPO }).tests;
  assert.deepEqual(pickedMobileCore, [
    "tests/unit/mobile/mobile-platform-imports.test.mjs",
    "tests/unit/mobile/mobile-biometric-approval.test.mjs",
  ]);
  assert.deepEqual(select({ changed: ["src/mobile/src/ui/notes.md"], pages: [], unitTests: mobileTests, root: REPO }).tests, []);
  const desktopTests = [
    "tests/unit/island/panel-no-scrollbar.test.mjs",
    "tests/unit/island/reduced-motion.test.mjs",
    "tests/unit/island/island-runner-allowlist.test.mjs",
    "tests/unit/settings/feature-boundaries.test.mjs",
    "tests/scripts/check-shell-imports.test.mjs",
    "packages/plugin-base/test/boundary.test.mjs",
  ].map((file) => path.join(REPO, file));
  assert.deepEqual(
    select({ changed: ["src/desktop/ui/windows/island/sub/NewStyle.css"], pages: [], unitTests: desktopTests, root: REPO }).tests,
    ["tests/unit/island/panel-no-scrollbar.test.mjs", "tests/unit/island/reduced-motion.test.mjs"],
  );
  assert.deepEqual(
    select({ changed: ["src/desktop/ui/windows/island/sub/NewWidget.tsx"], pages: [], unitTests: desktopTests, root: REPO }).tests,
    ["tests/unit/island/island-runner-allowlist.test.mjs", "tests/unit/settings/feature-boundaries.test.mjs", "tests/scripts/check-shell-imports.test.mjs"],
  );
  assert.deepEqual(
    select({ changed: ["packages/plugin-base/src/newUtil.mjs"], pages: [], unitTests: desktopTests, root: REPO }).tests,
    ["packages/plugin-base/test/boundary.test.mjs"],
  );
});

test("scan-test rules respect directory boundaries, file extensions, Windows separators, and point to real paths", () => {
  const rule = { test: "t.test.mjs", dirs: ["src/mobile/src/ui"], exts: [".tsx"] };
  assert.equal(matchesScanRule("src/mobile/src/ui/New.tsx", rule), true);
  assert.equal(matchesScanRule("src\\mobile\\src\\ui\\nested\\New.tsx", rule), true);
  assert.equal(matchesScanRule("src/mobile/src/ui-extra/New.tsx", rule), false);
  assert.equal(matchesScanRule("src/mobile/src/ui/New.ts", rule), false);
  const seen = new Set();
  for (const entry of SCAN_TESTS) {
    assert.equal(seen.has(entry.test), false, `duplicate scan-test entry: ${entry.test}`);
    seen.add(entry.test);
    assert.equal(existsSync(path.join(REPO, entry.test)), true, `missing test in SCAN_TESTS: ${entry.test}`);
    assert.ok(entry.dirs.length > 0, `empty dirs in SCAN_TESTS: ${entry.test}`);
    for (const dir of entry.dirs) {
      assert.equal(existsSync(path.join(REPO, dir)), true, `missing dir in SCAN_TESTS: ${dir} (${entry.test})`);
    }
  }
});

test("dist window smoke is scheduled when plugin slots, feature plugin files, window shells, builtins catalog, or vite chunking files change", () => {
  for (const hit of [
    "src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts",
    "src/desktop/ui/features/builtins.json",
    "src/desktop/ui/features/calendar/plugin/runners.tsx",
    "src/desktop/ui/features/todos/plugin/islandState.ts",
    "src/desktop/ui/features/todos/plugin/sub/helper.ts",
    "src/desktop/ui/windows/island/slots/runnerBuiltins.ts",
    "src/desktop/ui/windows/settings/slots/featureSettings.ts",
    "src/desktop/ui/windows/settings/SettingsWindow.tsx",
    "src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx",
    "src/desktop/ui/windows/desktop-widgets/DesktopWidgetsRunners.tsx",
    "src/desktop/ui/windows/side-dock/SideDockWindow.tsx",
    "src/desktop/ui/windows/side-dock/SideDockRunners.tsx",
    "src/desktop/ui/windows/screenshot/ScreenshotOverlay.tsx",
    "src/desktop/ui/main.tsx",
    "src/desktop/ui/windowServicesLoader.ts",
    "src/desktop/ui/vite.config.ts",
    "scripts/vite/leaf-chunks.mjs",
    "packages/plugin-base/src/client/slots.mjs",
    "scripts\\regression\\dist-window-smoke.mjs",
  ]) {
    assert.equal(needsDistSmoke([hit]), true, hit);
    const plan = buildPlan({ changed: [hit], linted: [], tests: [], pages: [], rust: null });
    assert.equal(plan.distSmoke, true, hit);
    assert.equal(planIsEmpty(plan), false, hit);
  }
  assert.equal(needsDistSmoke(["src/desktop/ui/features/todos/TodoPanel.tsx", "docs/README.md"]), false);
});
