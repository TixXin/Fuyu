import assert from "node:assert/strict";
import { test } from "node:test";
import { runSteps } from "../../../src/desktop/ui/features/actions/host/runner.mjs";
import { rowsOfTrace, rowsWhileRunning, topOf } from "../../../src/desktop/ui/features/actions/settings/trialProgress.ts";

const steps = { good: async () => "good", quiet: async () => null, bad: async () => { throw new Error("broken"); } };
const branch = (...then) => ({ type: "branch", when: { notEmpty: true }, then });

async function trial(list) {
  const trace = [];
  const result = await runSteps({ doc: { steps: list }, input: "x", steps, signal: new AbortController().signal, deadline: performance.now() + 60_000, trace });
  return { trace, result, rows: rowsOfTrace(list.length, trace).map(({ status, output }) => [status, output]) };
}

test("a trial run marks the steps the user sees, also when a branch ran several steps of its own", async () => {
  const done = await trial([branch({ type: "good" }, { type: "good" }), { type: "good" }, { type: "good" }]);
  assert.deepEqual(done.rows, [["ok", "good"], ["ok", "good"], ["ok", "good"]]);

  const failed = await trial([branch({ type: "good" }, { type: "bad" }), { type: "good" }]);
  assert.deepEqual(failed.rows, [["failed", "good"], ["waiting", null]]);
  assert.equal(topOf(failed.result.error.step, failed.trace), 1);
});

test("while it runs the steps before the current one are done and the rest wait", () => {
  assert.deepEqual(rowsWhileRunning(3, 2).map((row) => row.status), ["ok", "running", "waiting"]);
  assert.deepEqual(rowsWhileRunning(2, 0).map((row) => row.status), ["waiting", "waiting"]);
});
