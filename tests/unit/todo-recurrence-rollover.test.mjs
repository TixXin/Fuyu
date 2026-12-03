import assert from "node:assert/strict";
import test from "node:test";
import { recurrencesLeftBehind } from "../../src/features/todos/recurrence.ts";

const todo = (overrides) => ({ id: "t", title: "背单词", completed: false, createdAt: 1, ...overrides });

test("a daily todo left unchecked comes back the next day", () => {
  const plans = recurrencesLeftBehind([todo({ recurrence: { kind: "daily" }, project: "学习", priority: "high" })], [], "2026-12-01");
  assert.deepEqual(plans, [
    { title: "背单词", date: "2026-12-02", project: "学习", tags: { priority: "high", color: undefined, recurrence: { kind: "daily" } } },
  ]);
});

test("a weekly todo left unchecked comes back a week later", () => {
  const plans = recurrencesLeftBehind([todo({ recurrence: { kind: "weekly" } })], [], "2026-12-01");
  assert.equal(plans[0].date, "2026-12-08");
});

test("todos without a repeat, or already checked off, plan nothing", () => {
  assert.deepEqual(recurrencesLeftBehind([todo({}), todo({ completed: true, recurrence: { kind: "daily" } })], [], "2026-12-01"), []);
});

test("an occurrence already waiting in the schedule is not planned twice", () => {
  const scheduled = [{ id: "s", title: "背单词", date: "2026-12-02", createdAt: 1, recurrence: { kind: "daily" } }];
  assert.deepEqual(recurrencesLeftBehind([todo({ recurrence: { kind: "daily" } })], scheduled, "2026-12-01"), []);
  const twins = [todo({ id: "a", recurrence: { kind: "daily" } }), todo({ id: "b", recurrence: { kind: "daily" } })];
  assert.equal(recurrencesLeftBehind(twins, [], "2026-12-01").length, 1);
});
