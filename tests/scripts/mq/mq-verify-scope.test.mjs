import assert from "node:assert/strict";
import test from "node:test";
import { verifyRequest } from "../../../scripts/mq/verify.mjs";
import { verifyBusyNote } from "../../../scripts/mq/verifyLock.mjs";
import { planIncrementalSteps, suggestBisect } from "../../../scripts/mq/verifyScope.mjs";

const A = "a".repeat(40);
const B = "b".repeat(40);
const C = "c".repeat(40);

const recordWith = (sha, steps, history = []) => ({
  sha,
  passed: Object.fromEntries(steps.map((step) => [step, { at: 1, sha }])),
  failedPages: [],
  verifiedHistory: history,
});

test("planIncrementalSteps carries exe and regression when delta touches only docs and scripts", () => {
  const prev = recordWith(A, ["verify", "regression", "exe", "ci"]);
  const plan = planIncrementalSteps({
    previous: prev,
    sha: B,
    requestedSteps: ["verify", "regression", "exe", "ci"],
    isAncestor: (a, b) => a === A && b === B,
    diffFiles: () => ["docs/README.md", "scripts/check/check-doc-index.mjs"],
  });
  assert.deepEqual(plan.carried, { exe: A, regression: A });
  assert.deepEqual(plan.runSteps, ["verify", "ci"]);
});

test("planIncrementalSteps reruns regression on UI changes while still carrying exe", () => {
  const prev = recordWith(A, ["verify", "regression", "exe", "ci"]);
  const plan = planIncrementalSteps({
    previous: prev,
    sha: B,
    requestedSteps: ["verify", "regression", "exe", "ci"],
    isAncestor: (a, b) => a === A && b === B,
    diffFiles: () => ["src/desktop/ui/windows/island/IslandApp.tsx"],
  });
  assert.deepEqual(plan.carried, { exe: A });
  assert.deepEqual(plan.runSteps, ["verify", "regression", "ci"]);
});

test("planIncrementalSteps reruns exe on Rust changes while carrying regression", () => {
  const prev = recordWith(A, ["verify", "regression", "exe", "ci"]);
  const plan = planIncrementalSteps({
    previous: prev,
    sha: B,
    requestedSteps: ["verify", "regression", "exe", "ci"],
    isAncestor: (a, b) => a === A && b === B,
    diffFiles: () => ["src/desktop/tauri/src/lib.rs"],
  });
  assert.deepEqual(plan.carried, { regression: A });
  assert.deepEqual(plan.runSteps, ["verify", "exe", "ci"]);
});

test("planIncrementalSteps respects --full and falls back to verifiedHistory after partial runs", () => {
  const partial = recordWith(B, ["exe"], [{ sha: A, at: 1 }]);
  const fullPlan = planIncrementalSteps({
    previous: partial,
    sha: C,
    requestedSteps: ["verify", "regression", "exe", "ci"],
    full: true,
    isAncestor: () => true,
    diffFiles: () => ["docs/README.md"],
  });
  assert.deepEqual(fullPlan.carried, {});
  assert.deepEqual(fullPlan.runSteps, ["verify", "regression", "exe", "ci"]);

  const incPlan = planIncrementalSteps({
    previous: partial,
    sha: C,
    requestedSteps: ["verify", "regression", "exe", "ci"],
    isAncestor: (anc, desc) => desc === C && (anc === A || anc === B),
    diffFiles: () => ["scripts/check/check-doc-age.mjs"],
  });
  assert.deepEqual(incPlan.carried, { exe: B, regression: A });
  assert.deepEqual(incPlan.runSteps, ["verify", "ci"]);
});

test("verifyRequest supports --full and verifyBusyNote announces piggybacking on newer commits", () => {
  assert.equal(verifyRequest(["--full"]).full, true);
  assert.equal("full" in verifyRequest([]), false);
  const note = verifyBusyNote({ pid: 99, sha: B, since: 0 }, { file: "/tmp/lock", elapsed: () => "10秒", at: 10_000, piggyback: true });
  assert.match(note, /搭车等它结束并直接复用结果/);
});

test("suggestBisect returns midpoint for multi-commit batches and null for single commits", () => {
  assert.equal(suggestBisect([]), null);
  assert.equal(suggestBisect([A]), null);
  assert.deepEqual(suggestBisect([A, B]), { count: 2, first: A, last: B, midpoint: A });
  const D = "d".repeat(40);
  const E = "e".repeat(40);
  assert.deepEqual(suggestBisect([A, B, C, D, E]), { count: 5, first: A, last: E, midpoint: C });
});
