import assert from "node:assert/strict";
import test from "node:test";
import { isSameConfirmTarget, keepValidConfirmTarget, stepConfirmTarget } from "../../../src/desktop/ui/features/todos/todoDeleteConfirm.ts";

test("stepConfirmTarget arms on first click and confirms only on second click of the same target", () => {
  const first = stepConfirmTarget(null, { kind: "todo", id: "a" });
  assert.deepEqual(first, { next: { kind: "todo", id: "a" }, confirmed: false });
  const switched = stepConfirmTarget(first.next, { kind: "todo", id: "b" });
  assert.deepEqual(switched, { next: { kind: "todo", id: "b" }, confirmed: false });
  const switchedKind = stepConfirmTarget(switched.next, { kind: "clearDone" });
  assert.deepEqual(switchedKind, { next: { kind: "clearDone" }, confirmed: false });
  assert.deepEqual(stepConfirmTarget(switchedKind.next, { kind: "clearDone" }), { next: null, confirmed: true });
  const sched = stepConfirmTarget(null, { kind: "scheduled", id: "s1" });
  assert.deepEqual(sched, { next: { kind: "scheduled", id: "s1" }, confirmed: false });
  assert.deepEqual(stepConfirmTarget(sched.next, { kind: "scheduled", id: "s1" }), { next: null, confirmed: true });
});

test("isSameConfirmTarget distinguishes todo, scheduled and clearDone targets even with identical ids", () => {
  assert.equal(isSameConfirmTarget({ kind: "todo", id: "x" }, { kind: "scheduled", id: "x" }), false);
  assert.equal(isSameConfirmTarget({ kind: "todo", id: "x" }, { kind: "todo", id: "x" }), true);
  assert.equal(isSameConfirmTarget({ kind: "clearDone" }, { kind: "clearDone" }), true);
  assert.equal(isSameConfirmTarget(null, { kind: "clearDone" }), false);
});

test("keepValidConfirmTarget clears confirmation when item disappears, doneCount hits zero, or tab changes", () => {
  const todos = [{ id: "t1", completed: false }, { id: "t2", completed: true }];
  const openOnly = [{ id: "t1", completed: false }];
  const sched = [{ id: "s1" }];
  assert.deepEqual(keepValidConfirmTarget({ kind: "todo", id: "t1" }, "today", todos, sched), { kind: "todo", id: "t1" });
  assert.equal(keepValidConfirmTarget({ kind: "todo", id: "missing" }, "today", todos, sched), null);
  assert.equal(keepValidConfirmTarget({ kind: "todo", id: "t1" }, "daily", todos, sched), null);
  assert.deepEqual(keepValidConfirmTarget({ kind: "clearDone" }, "today", todos, sched), { kind: "clearDone" });
  assert.equal(keepValidConfirmTarget({ kind: "clearDone" }, "today", openOnly, sched), null);
  assert.equal(keepValidConfirmTarget({ kind: "clearDone" }, "archive", todos, sched), null);
  assert.equal(keepValidConfirmTarget({ kind: "scheduled", id: "s1" }, "today", todos, sched), null);
  assert.deepEqual(keepValidConfirmTarget({ kind: "scheduled", id: "s1" }, "upcoming", todos, sched), { kind: "scheduled", id: "s1" });
  assert.equal(keepValidConfirmTarget({ kind: "scheduled", id: "gone" }, "upcoming", todos, sched), null);
});
