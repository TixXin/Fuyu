import assert from "node:assert/strict";
import test from "node:test";
import { classifyNextScope } from "../../../scripts/ci/next-scope.mjs";
import { classifyCiScope, evaluateCheckGate } from "../../../scripts/ci/scope.mjs";

const crate = (dir, name, deps = [], manifest = {}) => ({ workspace: dir.startsWith("app") ? "app" : "next", dir: `src/fuyu/${dir}`, name, manifest: { package: manifest }, inherited: {}, deps: deps.map((dep) => ({ path: `src/fuyu/${dep}` })) });
const PACKAGES = [crate("sdk/api", "fuyu-api"), crate("sdk/cli", "fuyu-command", ["sdk/api"], { publish: false }), crate("plugins/todos", "todos", ["sdk/api"]), crate("app/kernel", "app-kernel", ["sdk/api"])];
const next = (files, options = {}) => classifyNextScope(files, { packages: PACKAGES, exists: () => true, ...options });
const old = (files) => classifyCiScope(files, { event: "pull_request", readFile: () => "" });
const SKIPPED = { docs: false, frontend: false, regression: false, rust: false, rustMacos: false, mobile: false };

test("a batch that only changes the new tree runs none of the old jobs", () => {
  assert.deepEqual(old(["src/fuyu/plugins/todos/src/lib.rs", "src/fuyu/Cargo.toml"]), SKIPPED);
  assert.deepEqual(old(["src/fuyu/app/kernel/src/lib.rs", "docs/tasks/H/H1.md"]), { ...SKIPPED, docs: true });
});

test("a batch that only changes the old app runs none of the new jobs", () => {
  const scope = next(["src/desktop/tauri/src/lib.rs", "src/fuyu/README.md"]);
  assert.deepEqual([scope.next, scope.nextApp, scope.nextAppMacos], [false, false, false]);
});

test("a new manifest next to one old Rust file does not call the old Mac job", () => {
  const scope = old(["src/desktop/tauri/src/win32/a.rs", "src/fuyu/app/Cargo.toml"]);
  assert.deepEqual([scope.rust, scope.rustMacos, scope.frontend], [true, false, true]);
});

test("each new job runs for the part of the tree it covers", () => {
  const app = next(["src/fuyu/app/kernel/src/lib.rs"]);
  assert.deepEqual([app.next, app.nextCompile, app.nextApp, app.nextAppMacos, app.nextPlugins], [true, false, true, false, ""]);
  const sdk = next(["src/fuyu/sdk/api/src/lib.rs"]);
  assert.deepEqual([sdk.nextCompile, sdk.nextApp, sdk.nextCli, sdk.nextPlugins, sdk.nextPublish], [true, true, false, "-p todos", "-p fuyu-api"]);
  const mac = next(["src/fuyu/app/system/base/src/a/mac.rs"]);
  assert.equal(mac.nextAppMacos, true);
  const cli = next(["src/fuyu/sdk/cli/src/main.rs"]);
  assert.deepEqual([cli.nextCli, cli.nextAppMacos, cli.nextPlugins], [true, true, ""]);
});

test("the page program is built on both systems only when it changes", () => {
  const page = next(["src/fuyu/page/src/mac.rs"]);
  assert.deepEqual([page.next, page.nextPage, page.nextCompile, page.nextApp, page.nextAppMacos], [true, true, false, false, false]);
  assert.equal(next(["src/fuyu/app/kernel/src/lib.rs"]).nextPage, false);
  assert.equal(next(["rust-toolchain.toml"]).nextPage, true);
});

test("the command line is tested when the app changes the names both go by", () => {
  for (const file of ["src/fuyu/app/fuyu/src/places.rs", "src/fuyu/app/kernel/src/home.rs"]) assert.deepEqual([next([file]).nextApp, next([file]).nextCli], [true, true], file);
  assert.equal(next(["src/fuyu/app/kernel/src/lib.rs"]).nextCli, false);
});

test("nothing new runs before the new workspace exists", () => {
  assert.equal(next([".github/workflows/ci.yml"], { full: true, exists: () => false }).next, false);
  assert.equal(next([".github/workflows/ci.yml"], { full: true }).nextAppMacos, true);
});

test("the gate fails when a wanted new job did not succeed", () => {
  const scope = { ...SKIPPED, next: true, nextApp: false, nextAppMacos: false };
  const results = { scope: "success", docs: "skipped", frontend: "skipped", regression: "skipped", rust: "skipped", rustMacos: "skipped", mobile: "skipped" };
  assert.equal(evaluateCheckGate(scope, { ...results, next: "success" }), true);
  assert.equal(evaluateCheckGate(scope, { ...results, next: "skipped" }), false);
  assert.equal(evaluateCheckGate(scope, { ...results, next: "failure" }), false);
});
