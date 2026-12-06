import assert from "node:assert/strict";
import test from "node:test";
import { runTodoApiCall } from "../../src/features/todos/apiCommands.ts";
import { normalizeTodo } from "../../src/features/todos/normalize.ts";
import { parseRecurrenceRemaining, planNextOccurrence, readRecurrence, recurrencesLeftBehind, sameRecurrence } from "../../src/features/todos/recurrence.ts";
import { normalizeScheduledTodo, toTodoItems } from "../../src/features/todos/schedule.ts";
import { withTags } from "../../src/features/todos/tags.ts";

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

test("readRecurrence and sameRecurrence preserve optional remaining counts without changing legacy data", () => {
  assert.deepEqual(readRecurrence({ kind: "daily" }), { kind: "daily" });
  assert.deepEqual(readRecurrence({ kind: "daily", remaining: 3 }), { kind: "daily", remaining: 3 });
  assert.deepEqual(readRecurrence({ kind: "weekly", interval: 2, remaining: 5 }), { kind: "weekly", interval: 2, remaining: 5 });
  assert.deepEqual(readRecurrence({ kind: "daily", remaining: 0 }), { kind: "daily", remaining: 1 });
  assert.deepEqual(readRecurrence({ kind: "daily", remaining: 5000 }), { kind: "daily", remaining: 999 });
  assert.equal(sameRecurrence({ kind: "daily", remaining: 3 }, { kind: "daily", remaining: 3 }), true);
  assert.equal(sameRecurrence({ kind: "daily", remaining: 3 }, { kind: "daily", remaining: 2 }), false);
  assert.equal(sameRecurrence({ kind: "daily", remaining: 3 }, { kind: "daily" }), false);
  assert.equal(parseRecurrenceRemaining(" 3 "), 3);
  assert.equal(parseRecurrenceRemaining("0"), null);
  assert.equal(parseRecurrenceRemaining("-1"), null);
  assert.equal(parseRecurrenceRemaining("1000"), null);
  assert.equal(parseRecurrenceRemaining("2.5"), null);
});

test("repeating todos decrement remaining on completion and rollover, ignore re-checks, and stop at zero", () => {
  const day1 = todo({ recurrence: { kind: "daily", remaining: 3 }, project: "学习", priority: "high" });
  const plan1 = planNextOccurrence(day1, [], "2026-12-01");
  assert.deepEqual(plan1, {
    title: "背单词",
    date: "2026-12-02",
    project: "学习",
    tags: { priority: "high", color: undefined, recurrence: { kind: "daily", remaining: 2 } },
  });

  const scheduledForDay2 = [normalizeScheduledTodo({ id: "s2", title: plan1.title, date: plan1.date, createdAt: 2, project: plan1.project, ...plan1.tags })];
  assert.equal(planNextOccurrence(day1, scheduledForDay2, "2026-12-01"), null);
  assert.deepEqual(recurrencesLeftBehind([day1], scheduledForDay2, "2026-12-01"), []);

  const [day2] = toTodoItems(scheduledForDay2);
  assert.deepEqual(day2.recurrence, { kind: "daily", remaining: 2 });

  const [plan2] = recurrencesLeftBehind([day2], [], "2026-12-02");
  assert.deepEqual(plan2.tags.recurrence, { kind: "daily", remaining: 1 });
  assert.equal(plan2.date, "2026-12-03");

  const day3 = normalizeTodo({ id: "t3", title: plan2.title, completed: false, createdAt: 3, ...plan2.tags });
  assert.deepEqual(day3.recurrence, { kind: "daily", remaining: 1 });
  assert.equal(planNextOccurrence(day3, [], "2026-12-03"), null);
  assert.deepEqual(recurrencesLeftBehind([day3], [], "2026-12-03"), []);

  const cleared = withTags(day1, { recurrence: undefined });
  assert.equal(cleared.recurrence, undefined);
});
