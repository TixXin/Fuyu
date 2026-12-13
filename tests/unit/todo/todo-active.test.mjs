import assert from "node:assert/strict";
import test from "node:test";
import {
  activeSubtaskOf,
  activeTodoTitle,
  adoptActiveTodo,
  isInProgress,
  latestStartedId,
  toggleStarted,
  toggleSubtaskStarted,
} from "../../../src/desktop/ui/features/todos/activeTodos.ts";
import { normalizeTodo } from "../../../src/desktop/ui/features/todos/normalize.ts";

const todo = (id, fields = {}) => ({ id, title: id, completed: false, createdAt: 0, ...fields });

test("starting one todo leaves the others in progress, and the newest is the active one", () => {
  let todos = [todo("a"), todo("b"), todo("c")];
  todos = toggleStarted(todos, "a", 10);
  todos = toggleStarted(todos, "b", 20);
  assert.deepEqual(todos.filter(isInProgress).map((item) => item.id), ["a", "b"]);
  assert.equal(latestStartedId(todos), "b");
  todos = toggleStarted(todos, "b", 30);
  assert.equal(todos[1].startedAt, undefined);
  assert.equal("startedAt" in todos[1], false);
  assert.equal(latestStartedId(todos), "a");
  assert.equal(latestStartedId(toggleStarted(todos, "a", 40)), null);
});

test("done todos are never in progress and cannot be started", () => {
  const todos = [todo("a", { completed: true, startedAt: 5 }), todo("b", { startedAt: 3 })];
  assert.equal(latestStartedId(todos), "b");
  assert.deepEqual(toggleStarted(todos, "a", 9), todos);
});

test("an active todo from older data or another version becomes in progress", () => {
  const todos = [todo("a", { startedAt: 50 }), todo("b")];
  const adopted = adoptActiveTodo(todos, "b", 10);
  assert.equal(adopted[1].startedAt, 51);
  assert.equal(latestStartedId(adopted), "b");
  assert.equal(adoptActiveTodo(todos, "a", 10), todos);
  assert.equal(adoptActiveTodo(todos, "zzz", 10), todos);
  assert.equal(adoptActiveTodo(todos, null, 10), todos);
});

test("normalize keeps the start time only on open todos", () => {
  assert.equal(normalizeTodo(todo("a", { startedAt: 7 })).startedAt, 7);
  assert.equal("startedAt" in normalizeTodo(todo("a", { startedAt: 7, completed: true })), false);
  assert.equal("startedAt" in normalizeTodo(todo("a", { startedAt: "7" })), false);
});

test("starting a subtask marks its parent in progress, switches cleanly, and stops from either row", () => {
  const initial = [
    todo("p1", {
      title: "发布版本",
      subtasks: [
        { id: "s1", title: "核对日志", completed: false },
        { id: "s2", title: "跑回归页", completed: false },
        { id: "s3", title: "已做完", completed: true },
      ],
    }),
  ];

  const startedS1 = toggleSubtaskStarted(initial, "p1", "s1", 100);
  assert.equal(isInProgress(startedS1[0]), true);
  assert.equal(latestStartedId(startedS1), "p1");
  assert.equal(activeSubtaskOf(startedS1[0])?.id, "s1");
  assert.equal(activeTodoTitle(startedS1[0]), "核对日志");

  const switchedS2 = toggleSubtaskStarted(startedS1, "p1", "s2", 200);
  assert.equal(switchedS2[0].startedAt, 200);
  assert.equal(activeSubtaskOf(switchedS2[0])?.id, "s2");
  assert.equal(activeTodoTitle(switchedS2[0]), "跑回归页");

  const stoppedBySubtask = toggleSubtaskStarted(switchedS2, "p1", "s2", 300);
  assert.equal(isInProgress(stoppedBySubtask[0]), false);
  assert.equal("startedAt" in stoppedBySubtask[0], false);
  assert.equal("activeSubtaskId" in stoppedBySubtask[0], false);
  assert.equal(activeTodoTitle(stoppedBySubtask[0]), "发布版本");

  const stoppedByParent = toggleStarted(startedS1, "p1", 400);
  assert.equal(isInProgress(stoppedByParent[0]), false);
  assert.equal("activeSubtaskId" in stoppedByParent[0], false);

  assert.deepEqual(toggleSubtaskStarted(initial, "p1", "s3", 500), initial);
  assert.deepEqual(toggleSubtaskStarted(initial, "p1", "missing", 500), initial);
  const doneParent = [todo("p2", { completed: true, subtasks: [{ id: "s1", title: "x", completed: false }] })];
  assert.deepEqual(toggleSubtaskStarted(doneParent, "p2", "s1", 500), doneParent);
});

test("normalize keeps activeSubtaskId only when todo is in progress and subtask is open", () => {
  const subtasks = [
    { id: "open", title: "未完成", completed: false },
    { id: "done", title: "已完成", completed: true },
  ];
  assert.equal(normalizeTodo(todo("a", { startedAt: 10, activeSubtaskId: "open", subtasks })).activeSubtaskId, "open");
  assert.equal("activeSubtaskId" in normalizeTodo(todo("a", { activeSubtaskId: "open", subtasks })), false);
  assert.equal("activeSubtaskId" in normalizeTodo(todo("a", { startedAt: 10, activeSubtaskId: "done", subtasks })), false);
  assert.equal("activeSubtaskId" in normalizeTodo(todo("a", { startedAt: 10, activeSubtaskId: "ghost", subtasks })), false);
  assert.equal("activeSubtaskId" in normalizeTodo(todo("a", { completed: true, startedAt: 10, activeSubtaskId: "open", subtasks })), false);
});
