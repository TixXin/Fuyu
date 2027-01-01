import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { classifyNextScope } from "../../../scripts/ci/next-scope.mjs";
import { classifyCiScope } from "../../../scripts/ci/scope.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const YML = readFileSync(path.join(ROOT, ".github/workflows/ci.yml"), "utf8").replace(/\r\n/g, "\n");
const NEW_JOBS = { next: "next", "next-app": "next_app", "next-app-macos": "next_app_macos", "next-page": "next_page" };

const crate = (dir, name, deps = []) => ({ workspace: dir.startsWith("app") ? "app" : "next", dir: `src/fuyu/${dir}`, name, manifest: { package: {} }, inherited: {}, deps: deps.map((dep) => ({ path: `src/fuyu/${dep}` })) });
const PACKAGES = [crate("sdk/api", "fuyu-api"), crate("plugins/todos", "todos", ["sdk/api"]), crate("app/kit", "app-kit", ["sdk/api"])];
const BASH = findBash();

function scopes(files) {
  return {
    old: classifyCiScope(files, { event: "pull_request", readFile: () => "" }),
    next: classifyNextScope(files, { packages: PACKAGES, exists: () => true }),
  };
}

function wanted({ old, next }) {
  return {
    docs: old.docs, frontend: old.frontend, regression: old.regression, rust: old.rust, "rust-macos": old.rustMacos, mobile: old.mobile,
    next: next.next, "next-app": next.nextApp, "next-app-macos": next.nextAppMacos, "next-page": next.nextPage,
  };
}

const upper = (job) => job.replaceAll("-", "_").toUpperCase();

function gate(want, results) {
  const env = { ...process.env, SCOPE: "success", MAC_VERIFIED: "false" };
  for (const job of Object.keys(want)) {
    env[`RUN_${upper(job)}`] = String(want[job]);
    env[upper(job)] = results[job] ?? (want[job] ? "success" : "skipped");
  }
  return spawnSync(BASH, ["-e", "-c", checkScript()], { env, encoding: "utf8" }).status;
}

function findBash() {
  const candidates = process.platform === "win32" ? ["C:\\Program Files\\Git\\bin\\bash.exe", "bash"] : ["bash"];
  return candidates.find((candidate) => spawnSync(candidate, ["-c", "echo ok"], { encoding: "utf8" }).stdout?.trim() === "ok");
}

function checkScript() {
  const run = YML.slice(YML.indexOf("\n  check:\n")).match(/\n        run: \|\n([\s\S]+)$/);
  return run[1].split("\n").map((line) => line.replace(/^ {10}/, "")).join("\n");
}

test("each new job runs only when the scope asks, and the gate reads its result", () => {
  for (const [job, output] of Object.entries(NEW_JOBS)) {
    assert.ok(YML.includes(`\n  ${job}:\n    needs: scope\n    if: needs.scope.outputs.${output} == 'true'\n`), job);
    assert.ok(YML.includes(`      ${output}: \${{ steps.scope.outputs.${output} }}\n`), output);
    assert.ok(YML.includes(`RUN_${upper(job)}: \${{ needs.scope.outputs.${output} }}\n`), job);
    assert.ok(YML.includes(`          ${upper(job)}: \${{ needs.${job}.result }}\n`), job);
  }
});

test("a batch that only changes src/fuyu skips every old compile job and the gate still passes", () => {
  const want = wanted(scopes(["src/fuyu/app/kit/src/lib.rs", "src/fuyu/plugins/todos/src/lib.rs"]));
  assert.deepEqual([want.rust, want["rust-macos"], want.frontend, want.regression, want.mobile], [false, false, false, false, false]);
  assert.deepEqual([want.next, want["next-app"], want["next-app-macos"]], [true, true, true]);
  assert.equal(gate(want, {}), 0);
});

test("the gate fails when a wanted new job failed, was cancelled or never ran", () => {
  const want = wanted(scopes(["src/fuyu/app/kit/src/lib.rs", "src/fuyu/plugins/todos/src/lib.rs", "src/fuyu/page/src/main.rs"]));
  for (const job of Object.keys(NEW_JOBS)) {
    for (const result of ["failure", "cancelled", "skipped"]) assert.notEqual(gate(want, { [job]: result }), 0, `${job} ${result}`);
  }
});

test("a batch that changes both trees needs both sides to pass", () => {
  const want = wanted(scopes(["src/desktop/tauri/src/lib.rs", "src/fuyu/plugins/todos/src/lib.rs"]));
  assert.deepEqual([want.rust, want.frontend, want.next], [true, true, true]);
  assert.equal(gate(want, {}), 0);
  for (const job of ["rust", "frontend", "next"]) {
    for (const result of ["failure", "cancelled", "skipped"]) assert.notEqual(gate(want, { [job]: result }), 0, `${job} ${result}`);
  }
});
