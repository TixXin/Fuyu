import assert from "node:assert/strict";
import test from "node:test";
import { runTodoApiCall } from "../../src/features/todos/apiCommands.ts";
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

test("checking a todo off through the API reports it so its next repeat gets queued", () => {
  const state = { date: "2026-12-01", todos: [todo({ recurrence: { kind: "daily" } })], scheduledTodos: [], activeTodoId: null, dailyNote: "", archives: [] };
  const create = { id: "new", now: 2 };
  const done = runTodoApiCall("todos.update", { id: "t", completed: true }, state, create);
  assert.equal(done.change.completed.id, "t");
  assert.equal(done.change.completed.completed, true);
  const doneState = { ...state, todos: done.change.todos };
  assert.equal(runTodoApiCall("todos.update", { id: "t", completed: true }, doneState, create).change.completed, undefined);
  assert.equal(runTodoApiCall("todos.update", { id: "t", completed: false }, doneState, create).change.completed, undefined);
  assert.equal(runTodoApiCall("todos.update", { id: "t", title: "背单词 30 个" }, state, create).change.completed, undefined);
});
