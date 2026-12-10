import assert from "node:assert/strict";
import test from "node:test";
import {
  archiveSnapshotId,
  mergeArchiveTodos,
  originTodoId,
  toArchiveSnapshotTodos,
} from "../../../src/desktop/ui/features/todos/archiveSnapshot.ts";
import { normalizeLocalTodoKeys, normalizeTodo } from "../../../src/desktop/ui/features/todos/normalize.ts";
import { normalizeScheduledTodo, toTodoItems } from "../../../src/desktop/ui/features/todos/schedule.ts";
import {
  adoptTodoFileData,
  flushTodoChanges,
  queueTodoChange,
  subscribeTodoFile,
  switchToTodoFile,
  todoFileData,
} from "../../../src/desktop/ui/features/todos/todoStore.ts";

Object.defineProperty(globalThis, "window", {
  configurable: true,
  value: { crypto: globalThis.crypto, setTimeout: globalThis.setTimeout },
});

test("legacy localStorage sample migrates cleanly without field loss or unexpected new fields", () => {
  const legacyTodos = [
    {
      id: "legacy-1",
      title: "09:30 准备周会",
      completed: false,
      createdAt: 1764000000000,
      project: "工作",
      priority: "high",
      deadline: "2026-12-08",
      carriedFrom: "2026-12-05",
      subtasks: [{ id: "sub-1", title: "整理数据", completed: true }],
      note: "带会议纪要",
      focusMinutes: 25,
      focusedAt: 1764001500000,
    },
  ];
  const legacyScheduled = [
    {
      id: "legacy-s1",
      title: "提交报销",
      date: "2026-12-10",
      createdAt: 1764000000100,
      project: "行政",
      recurrence: { kind: "monthly", monthDay: 10, remaining: 3 },
      deadline: "2026-12-12",
    },
  ];
  const legacyArchives = [
    {
      date: "2026-12-05",
      todos: [{ id: "legacy-a1", title: "昨日任务", completed: true, createdAt: 1763900000000 }],
      dailyNote: "昨日笔记",
      savedAt: 1763950000000,
      savedToDisk: true,
      filePath: "D:\\todos\\2026-12-05.md",
    },
  ];

  const migrated = normalizeLocalTodoKeys({
    "focusd-island-todos": JSON.stringify(legacyTodos),
    "focusd-island-scheduled-todos": JSON.stringify(legacyScheduled),
    "focusd-island-archives": JSON.stringify(legacyArchives),
    "focusd-island-daily-note": "今日笔记",
    "focusd-island-active-todo": "legacy-1",
    "focusd-island-current-date": "2026-12-06",
  });

  assert.equal(migrated.date, "2026-12-06");
  assert.equal(migrated.dailyNote, "今日笔记");
  assert.equal(migrated.activeTodoId, "legacy-1");
  assert.deepEqual(migrated.todos, legacyTodos);
  assert.deepEqual(migrated.scheduled, legacyScheduled);
  assert.deepEqual(migrated.archives, legacyArchives);
  assert.equal("entityId" in migrated.todos[0], false);
  assert.equal("seriesId" in migrated.todos[0], false);
  assert.equal("timeOfDay" in migrated.todos[0], false);
});

test("entity alignment preserves subtasks, carriedFrom, seriesId, and timeOfDay across scheduled and today", () => {
  const scheduled = normalizeScheduledTodo({
    id: "sched-1",
    title: "14:00 版本评审",
    date: "2026-12-08",
    createdAt: 1765000000000,
    project: "研发",
    priority: "high",
    carriedFrom: "2026-12-06",
    subtasks: [
      { id: "st-1", title: "核对清单", completed: false },
      { id: "st-2", title: "拉取日志", completed: true },
    ],
    note: "重点看同步兼容性",
    seriesId: "series-review",
    timeOfDay: "14:00",
    recurrence: { kind: "weekly", weekdays: [2], remaining: 4 },
  });
  assert.ok(scheduled);
  assert.deepEqual(scheduled.subtasks, [
    { id: "st-1", title: "核对清单", completed: false },
    { id: "st-2", title: "拉取日志", completed: true },
  ]);
  assert.equal(scheduled.carriedFrom, "2026-12-06");
  assert.equal(scheduled.seriesId, "series-review");
  assert.equal(scheduled.timeOfDay, "14:00");

  const [today] = toTodoItems([scheduled]);
  assert.deepEqual(today.subtasks, scheduled.subtasks);
  assert.equal(today.carriedFrom, "2026-12-06");
  assert.equal(today.seriesId, "series-review");
  assert.equal(today.timeOfDay, "14:00");
  assert.equal(today.completed, false);

  const normalizedInvalid = normalizeTodo({
    id: "t-bad",
    title: "测试时间校验",
    createdAt: 1,
    timeOfDay: "25:99",
    entityId: "   ",
    seriesId: " ser-1 ",
  });
  assert.equal(normalizedInvalid.timeOfDay, undefined);
  assert.equal(normalizedInvalid.entityId, undefined);
  assert.equal(normalizedInvalid.seriesId, "ser-1");
});

test("Scheme A archive snapshots isolate ids, stay idempotent, and dedupe against legacy raw ids", () => {
  const items = [
    {
      id: "todo-1",
      title: "未完成顺延",
      completed: false,
      createdAt: 100,
      updatedAt: "000000000000100-000001-deva",
      deviceId: "deva",
    },
    {
      id: "todo-2",
      title: "已完成归档",
      completed: true,
      createdAt: 200,
    },
  ];
  const snap = toArchiveSnapshotTodos(items, "2026-12-06");
  assert.equal(snap[0].id, "todo-1@2026-12-06");
  assert.equal(snap[0].entityId, "todo-1");
  assert.equal(snap[0].updatedAt, undefined);
  assert.equal(snap[0].deviceId, undefined);
  assert.equal(snap[1].id, "todo-2@2026-12-06");
  assert.equal(snap[1].entityId, "todo-2");

  const snapAgain = toArchiveSnapshotTodos(snap, "2026-12-06");
  assert.equal(snapAgain[0].id, "todo-1@2026-12-06");
  assert.equal(snapAgain[0].entityId, "todo-1");
  assert.equal(archiveSnapshotId("todo-1@2026-12-06", "2026-12-06"), "todo-1@2026-12-06");
  assert.equal(originTodoId(snap[0]), "todo-1");

  const legacyExisting = [
    { id: "todo-1", title: "旧版快照", completed: false, createdAt: 100 },
    { id: "remote-only", title: "远端独有", completed: true, createdAt: 300 },
  ];
  const merged = mergeArchiveTodos(legacyExisting, snap);
  assert.deepEqual(
    merged.map((todo) => originTodoId(todo)),
    ["todo-1", "remote-only", "todo-2"],
  );
});

test("flushTodoChanges drains pending writes and rollover adoption updates date atomically", async () => {
  const writes = [];
  let release;
  const writer = (change) => {
    writes.push(change);
    return new Promise((resolve) => {
      release = () => resolve({ revision: 2, conflicts: [], data: null });
    });
  };
  const base = {
    date: "2026-12-06",
    todos: [{ id: "t1", title: "草稿", completed: false, createdAt: 1 }],
    scheduled: [],
    archives: [],
    dailyNote: "",
    activeTodoId: null,
  };
  switchToTodoFile(base, 1, writer);
  const events = [];
  const stop = subscribeTodoFile((data, changed) => events.push([data.date, [...changed].sort()]));

  queueTodoChange({ dailyNote: "睡前记录" });
  const draining = flushTodoChanges();
  release();
  await draining;
  assert.equal(writes.length, 1);
  assert.equal(writes[0].dailyNote, "睡前记录");

  const rolled = {
    date: "2026-12-07",
    todos: [{ id: "t1", title: "草稿", completed: false, createdAt: 1, carriedFrom: "2026-12-06" }],
    scheduled: [],
    archives: [
      {
        date: "2026-12-06",
        todos: [{ id: "t1@2026-12-06", entityId: "t1", title: "草稿", completed: false, createdAt: 1 }],
        dailyNote: "睡前记录",
        savedAt: 500,
        savedToDisk: false,
      },
    ],
    dailyNote: "",
    activeTodoId: null,
  };
  adoptTodoFileData(rolled, 3, ["date", "todos", "scheduled", "archives", "dailyNote", "activeTodoId"]);
  assert.equal(todoFileData().date, "2026-12-07");
  assert.equal(todoFileData().todos[0].id, "t1");
  assert.equal(todoFileData().archives[0].todos[0].id, "t1@2026-12-06");
  assert.deepEqual(events[events.length - 1], ["2026-12-07", ["archives", "dailyNote", "date", "todos"]]);
  stop();
});
