import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { closure, select, specifiers } from "../../../scripts/regression/test-changed.mjs";

const REPO = path.resolve(import.meta.dirname, "..", "..", "..");

function fixture(files) {
  const root = mkdtempSync(path.join(tmpdir(), "test-changed-deps-"));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    writeFileSync(path.join(root, name), text);
  }
  return root;
}

test("explicit JSON imports, dynamic JSON imports with attributes, and asset imports enter the dependency graph without breaking directory index resolution", (t) => {
  const root = fixture({
    "tests/regression/shell.html": '<script type="module" src="./shell.tsx"></script>',
    "tests/regression/shell.tsx": 'import { Shell } from "../../src/shell";',
    "src/shell.tsx": 'import catalog from "./data/builtins.json" with { type: "json" };\nimport { sub } from "./sub";\nimport icon from "./icon.svg";\nexport const Shell = () => [catalog, sub, icon];',
    "src/data/builtins.json": '[{"id":"todos"}]',
    "src/sub/index.ts": 'export const load = () => import("./extra.json", { with: { type: "json" } });\nexport const sub = 1;',
    "src/sub/extra.json": '{"ok":true}',
    "src/icon.svg": "<svg/>",
    "tests/unit/shell.test.mjs": 'import { Shell } from "../../src/shell.tsx";\nvoid Shell;',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));

  assert.deepEqual(
    specifiers('import a from "./a.json" with { type: "json" };\nconst b = import("./b.json", { with: { type: "json" } });'),
    ["./a.json", "./b.json"],
  );

  const deps = closure(path.join(root, "src/shell.tsx"), root);
  assert.ok(deps.has("src/data/builtins.json"));
  assert.ok(deps.has("src/sub/index.ts"));
  assert.ok(deps.has("src/sub/extra.json"));
  assert.ok(deps.has("src/icon.svg"));

  const unitTests = [path.join(root, "tests/unit/shell.test.mjs")];
  const pick = (changed) => select({ changed, pages: ["shell.html"], unitTests, root });
  assert.deepEqual(pick(["src/data/builtins.json"]), { pages: ["shell.html"], tests: ["tests/unit/shell.test.mjs"], rust: null });
  assert.deepEqual(pick(["src/sub/extra.json"]), { pages: ["shell.html"], tests: ["tests/unit/shell.test.mjs"], rust: null });
  assert.deepEqual(pick(["src/icon.svg"]), { pages: ["shell.html"], tests: ["tests/unit/shell.test.mjs"], rust: null });
});

test("custom-loader unit tests follow transitive imports of loaded files, while non-loader tests that merely mention a path string do not", (t) => {
  const root = fixture({
    "src/ui/Shell.tsx": 'import { useLeaf } from "./useLeaf";\nimport catalog from "../builtins.json" with { type: "json" };\nexport { useLeaf, catalog };',
    "src/ui/useLeaf.ts": "export const useLeaf = () => 1;",
    "src/builtins.json": "[]",
    "src/mobile/app/(tabs)/_layout.tsx": 'import { tabHeight } from "../../src/tabHeight";\nexport { tabHeight };',
    "src/mobile/src/tabHeight.ts": "export const tabHeight = 48;",
    "tests/unit/loader.test.mjs": [
      'import { runInNewContext } from "node:vm";',
      'import ts from "typescript";',
      'const load = (p) => runInNewContext(ts.transpileModule(p, {}).outputText, {});',
      'load("src/ui/Shell.tsx");',
      'load("src/mobile/app/(tabs)/_layout.tsx");',
    ].join("\n"),
    "tests/unit/mention-only.test.mjs": 'const example = "src/ui/Shell.tsx";\nvoid example;',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const unitTests = ["loader", "mention-only"].map((name) => path.join(root, "tests/unit", `${name}.test.mjs`));
  const tests = (changed) => select({ changed, pages: [], unitTests, root }).tests;

  assert.deepEqual(tests(["src/builtins.json"]), ["tests/unit/loader.test.mjs"]);
  assert.deepEqual(tests(["src/ui/useLeaf.ts"]), ["tests/unit/loader.test.mjs"]);
  assert.deepEqual(tests(["src/mobile/src/tabHeight.ts"]), ["tests/unit/loader.test.mjs"]);
  assert.deepEqual(tests(["src/ui/Shell.tsx"]), ["tests/unit/loader.test.mjs", "tests/unit/mention-only.test.mjs"]);
});

test("a test that starts a script as a process is picked when a file that script imports changes", (t) => {
  const root = fixture({
    "scripts/mq/mq.mjs": 'import { verify } from "./verify.mjs";\nverify();',
    "scripts/mq/verify.mjs": 'export const verify = () => {};',
    "src/ui/Shell.ts": 'import "./leaf.ts";',
    "src/ui/leaf.ts": "export const leaf = 1;",
    "tests/scripts/starts.test.mjs": 'import { spawn } from "node:child_process";\nconst MQ = path.resolve(here, "../../scripts/mq/mq.mjs");\nspawn(process.execPath, [MQ, "verify"]);',
    "tests/scripts/names-source.test.mjs": 'import { spawnSync } from "node:child_process";\nspawnSync("git", ["log", "--", "src/ui/Shell.ts"]);',
    "tests/scripts/only-mentions.test.mjs": 'const file = "scripts/mq/mq.mjs";\nvoid file;',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const unitTests = ["starts", "names-source", "only-mentions"].map((name) => path.join(root, "tests/scripts", `${name}.test.mjs`));
  const tests = (changed) => select({ changed, pages: [], unitTests, root }).tests;
  assert.deepEqual(tests(["scripts/mq/verify.mjs"]), ["tests/scripts/starts.test.mjs"]);
  assert.deepEqual(tests(["src/ui/leaf.ts"]), []);
});

test("custom-loader tests using base directory literals or imported test helpers follow loaded targets and their transitive imports", (t) => {
  const root = fixture({
    "src/desktop/ui/windows/island/shader.ts": 'import { palette } from "./palette";\nexport { palette };',
    "src/desktop/ui/windows/island/palette.ts": "export const palette = [];",
    "src/desktop/ui/components/mark.css": ".mark {}",
    "src/desktop/ui/features/todos/useArchives.ts": 'import { formatDate } from "../../lib/date";\nexport { formatDate };',
    "src/desktop/ui/lib/date.ts": "export const formatDate = () => '';",
    "src/desktop/ui/features/updater/controller.ts": 'import { schedule } from "./schedule";\nexport { schedule };',
    "src/desktop/ui/features/updater/schedule.ts": "export const schedule = 1;",
    "src/desktop/ui/features/device/host.mjs": 'import { policy } from "./policy.mjs";\nexport { policy };',
    "src/desktop/ui/features/device/policy.mjs": "export const policy = 1;",
    "tests/unit/base-dir.test.mjs": [
      'import { runInNewContext } from "node:vm";',
      'import ts from "typescript";',
      'const SRC = path.resolve(dir, "../../src/desktop/ui");',
      'const load = (rel) => runInNewContext(ts.transpileModule(rel, {}).outputText, {});',
      'load("windows/island/shader.ts");',
      'read("components/mark.css");',
    ].join("\n"),
    "tests/unit/file-in-dir.test.mjs": [
      'import { runInNewContext } from "node:vm";',
      'import ts from "typescript";',
      'const DIR = path.resolve(dir, "../../src/desktop/ui/features/todos");',
      'const load = (p) => runInNewContext(ts.transpileModule(p, {}).outputText, {});',
      'load(path.join(DIR, "useArchives.ts"));',
    ].join("\n"),
    "tests/unit/runtimeHelper.mjs": [
      'import { runInNewContext } from "node:vm";',
      'import ts from "typescript";',
      'const code = ts.transpileModule("../../src/desktop/ui/features/updater/controller.ts", {}).outputText;',
      'export const run = () => runInNewContext(code, {});',
    ].join("\n"),
    "tests/unit/via-helper.test.mjs": 'import { run } from "./runtimeHelper.mjs";\nvoid run;',
    "tests/unit/urlHelper.mjs": 'export const HOST = new URL("../../src/desktop/ui/features/device/host.mjs", import.meta.url).href;',
    "tests/unit/via-url-helper.test.mjs": 'import { HOST } from "./urlHelper.mjs";\nvoid HOST;',
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const unitTests = ["base-dir", "file-in-dir", "via-helper", "via-url-helper"].map((name) => path.join(root, "tests/unit", `${name}.test.mjs`));
  const tests = (changed) => select({ changed, pages: [], unitTests, root }).tests;

  assert.deepEqual(tests(["src/desktop/ui/windows/island/palette.ts"]), ["tests/unit/base-dir.test.mjs"]);
  assert.deepEqual(tests(["src/desktop/ui/components/mark.css"]), ["tests/unit/base-dir.test.mjs"]);
  assert.deepEqual(tests(["src/desktop/ui/lib/date.ts"]), ["tests/unit/file-in-dir.test.mjs"]);
  assert.deepEqual(tests(["src/desktop/ui/features/updater/schedule.ts"]), ["tests/unit/via-helper.test.mjs"]);
  assert.deepEqual(tests(["src/desktop/ui/features/device/policy.mjs"]), ["tests/unit/via-url-helper.test.mjs"]);
});

test("in this repo, test:changed --dry-run picks island-overlay-dismiss and peer custom-loader tests for builtins.json and indirect source edits", () => {
  const dryRun = (file) => {
    const result = spawnSync(process.execPath, ["scripts/regression/test-changed.mjs", "--dry-run", file], { cwd: REPO, encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    return result.stdout.replace(/\r\n/g, "\n");
  };

  assert.match(dryRun("src/desktop/ui/features/builtins.json"), /^\s*测\s+tests\/unit\/island\/island-overlay-dismiss\.test\.mjs$/m);
  assert.match(dryRun("src/desktop/ui/windows/island/useCollapseOverlays.ts"), /^\s*测\s+tests\/unit\/island\/island-overlay-dismiss\.test\.mjs$/m);

  const unitTests = [
    "tests/unit/island/island-overlay-dismiss.test.mjs",
    "tests/unit/island/island-idle-animations.test.mjs",
    "tests/unit/island/row-menu-target.test.mjs",
    "tests/unit/release/rollback.test.mjs",
    "tests/unit/release/updater-controller.test.mjs",
    "tests/unit/mobile/mobile-surfaces.test.mjs",
    "tests/unit/mobile/mobile-tab-bar-layout.test.mjs",
    "tests/unit/plugin/plugin-cli-icon.test.mjs",
    "tests/unit/todo/todo-archive-sync.test.mjs",
  ].map((file) => path.join(REPO, file));
  const pick = (changed) => select({ changed, pages: [], unitTests, root: REPO }).tests;

  assert.ok(pick(["src/desktop/ui/features/plugin-kernel/builtinSwitches.ts"]).includes("tests/unit/island/island-overlay-dismiss.test.mjs"));
  assert.ok(pick(["src/desktop/ui/components/list/rowMenuPlace.ts"]).includes("tests/unit/island/row-menu-target.test.mjs"));
  assert.ok(pick(["src/desktop/ui/windows/island/glassShader.ts"]).includes("tests/unit/island/island-idle-animations.test.mjs"));
  assert.ok(pick(["src/desktop/ui/components/jellyfish/JellyfishMark.css"]).includes("tests/unit/island/island-idle-animations.test.mjs"));
  assert.ok(pick(["src/desktop/ui/features/updater/updaterController.ts"]).includes("tests/unit/release/rollback.test.mjs"));
  assert.ok(pick(["src/desktop/ui/features/updater/updaterController.ts"]).includes("tests/unit/release/updater-controller.test.mjs"));
  assert.ok(pick(["src/desktop/ui/features/plugin-kernel/host/mobileGrantsHost.mjs"]).includes("tests/unit/mobile/mobile-surfaces.test.mjs"));
  assert.ok(pick(["src/mobile/app/(tabs)/_layout.tsx"]).includes("tests/unit/mobile/mobile-tab-bar-layout.test.mjs"));
  assert.ok(pick(["packages/plugin-cli/src/icon/lucide.json"]).includes("tests/unit/plugin/plugin-cli-icon.test.mjs"));
  assert.ok(pick(["src/desktop/ui/lib/useVisibilityInterval.ts"]).includes("tests/unit/todo/todo-archive-sync.test.mjs"));
});
