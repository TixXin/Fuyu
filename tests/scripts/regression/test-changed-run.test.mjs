import assert from "node:assert/strict";
import test from "node:test";
import { exitCodeOf, summaryLines } from "../../../scripts/regression/plan-run.mjs";
import { runPlan } from "../../../scripts/regression/test-changed.mjs";

const PLAN = {
  docs: ["scripts/tasks/tasks.mjs check"],
  size: ["a.mjs"],
  lint: [["", ["a.mjs"]]],
  tsc: ["src/desktop/ui"],
  tests: ["tests/unit/a.test.mjs"],
  pages: ["settings.html"],
  rust: ["agent_status::"],
  rustTests: ["it"],
  clippy: true,
};

function fakeSpawn(failing) {
  const calls = [];
  const spawn = (command, args) => {
    const line = [command, ...args].join(" ");
    calls.push(line);
    return { status: failing.some((needle) => line.includes(needle)) ? 3 : 0 };
  };
  return { calls, spawn };
}

test("a failing first check does not stop the later ones from running", () => {
  const { calls, spawn } = fakeSpawn(["tasks.mjs check"]);
  const steps = runPlan(PLAN, spawn);
  assert.equal(calls.length, 9);
  assert.ok(calls.some((line) => line.includes("test:regression")));
  assert.ok(calls.some((line) => line.includes("clippy")));
  assert.equal(steps.length, 9);
  assert.equal(steps.filter((step) => step.status !== 0).length, 1);
  assert.equal(exitCodeOf(steps), 3);
});

test("every failing check is listed and the exit code is non-zero", () => {
  const { spawn } = fakeSpawn(["check-file-size", "eslint", "--test-timeout", "clippy"]);
  const steps = runPlan(PLAN, spawn);
  const lines = summaryLines(steps);
  assert.equal(lines[0], "[test:changed] 汇总：9 项，5 项通过，4 项没过");
  assert.ok(lines.some((line) => line.startsWith("  ✗ 单元测试")));
  assert.ok(lines.some((line) => line.startsWith("  ✗ 行数上限")));
  assert.ok(lines.some((line) => line.startsWith("  ✗ Rust clippy")));
  assert.ok(lines.some((line) => line.startsWith("  ✓ 回归页")));
  assert.notEqual(exitCodeOf(steps), 0);
});

test("everything passing gives exit code 0 and only check marks", () => {
  const { spawn } = fakeSpawn([]);
  const steps = runPlan(PLAN, spawn);
  assert.equal(exitCodeOf(steps), 0);
  assert.ok(summaryLines(steps).slice(1).every((line) => line.startsWith("  ✓")));
});

test("a spawn without a status counts as a failure", () => {
  const steps = runPlan({ ...PLAN, docs: [], size: [], lint: [], tsc: [], pages: [], rust: null, rustTests: [], clippy: false }, () => ({ status: null }));
  assert.deepEqual(steps.map((step) => step.status), [1]);
  assert.equal(exitCodeOf(steps), 1);
});

test("an empty run has no summary and exit code 0", () => {
  assert.deepEqual(summaryLines([]), []);
  assert.equal(exitCodeOf([]), 0);
});

test("distSmoke runs dist-window-smoke.mjs and fails the plan when it exits non-zero", () => {
  const { calls, spawn } = fakeSpawn(["dist-window-smoke.mjs"]);
  const steps = runPlan({ docs: [], size: [], lint: [], tsc: [], tests: [], pages: [], rust: null, rustTests: [], clippy: false, distSmoke: true }, spawn);
  assert.equal(calls.length, 1);
  assert.ok(calls[0].includes("scripts/regression/dist-window-smoke.mjs"));
  assert.equal(exitCodeOf(steps), 3);
});
