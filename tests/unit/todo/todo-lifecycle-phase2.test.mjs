import assert from "node:assert/strict";
import test from "node:test";
import {
  hasPendingRecurringSchedule,
  nextOccurrenceDate,
  planNextOccurrence,
  recurrencesLeftBehind,
} from "../../../src/desktop/ui/features/todos/recurrence.ts";
import {
  queueTodoChange,
  subscribeTodoFile,
  switchToTodoFile,
  todoFileData,
} from "../../../src/desktop/ui/features/todos/todoStore.ts";

Object.defineProperty(globalThis, "window", {
  configurable: true,
  value: { crypto: globalThis.crypto, setTimeout: globalThis.setTimeout },
});

test("frontend recurrence matches Rust golden table across all six kinds, lunar dates, and holidays", () => {
  const holidayMarks = new Map([
    ["2026-10-01", "off"],
    ["2026-10-02", "off"],
    ["2026-10-05", "off"],
    ["2026-10-10", "work"],
  ]);

  const cases = [
    ["2026-12-01", { kind: "daily" }, undefined, "2026-12-02"],
    ["2026-12-01", { kind: "daily", interval: 3 }, undefined, "2026-12-04"],
    ["2026-12-02", { kind: "weekly", weekdays: [1, 5] }, undefined, "2026-12-04"],
    ["2026-12-04", { kind: "weekly", weekdays: [1, 5] }, undefined, "2026-12-07"],
    ["2026-12-04", { kind: "weekly", interval: 2, weekdays: [1, 5] }, undefined, "2026-12-14"],
    ["2026-01-31", { kind: "monthly", monthDay: 31 }, undefined, "2026-02-28"],
    ["2026-02-28", { kind: "monthly", monthDay: 31 }, undefined, "2026-03-31"],
    ["2026-12-06", { kind: "monthly", monthDay: 15 }, undefined, "2026-12-15"],
    ["2026-12-20", { kind: "monthly", monthDay: 15 }, undefined, "2027-01-15"],
    ["2024-02-29", { kind: "yearly" }, undefined, "2025-02-28"],
    ["2027-02-28", { kind: "yearly", month: 2, monthDay: 29 }, undefined, "2028-02-29"],
    ["2026-12-07", { kind: "lunarYearly", month: 1, monthDay: 1 }, undefined, "2027-02-06"],
    ["2026-09-25", { kind: "lunarYearly", month: 8, monthDay: 15 }, undefined, "2027-09-15"],
    ["2025-07-24", { kind: "lunarYearly", month: 6, monthDay: 30 }, undefined, "2026-08-12"],
    ["2026-08-12", { kind: "lunarYearly", month: 6, monthDay: 30 }, undefined, "2027-08-01"],
    ["2026-09-30", { kind: "workdays" }, holidayMarks, "2026-10-06"],
    ["2026-10-09", { kind: "workdays" }, holidayMarks, "2026-10-10"],
    ["2026-10-09", { kind: "workdays" }, undefined, "2026-10-12"],
  ];

  for (const [from, rule, marks, expected] of cases) {
    assert.equal(nextOccurrenceDate(from, rule, marks), expected, `${from} ${JSON.stringify(rule)}`);
  }
});

test("seriesId deduplicates renamed recurring todos, keeps distinct series apart, and stays compatible with legacy items", () => {
  const scheduled = [
    {
      id: "s-1",
      title: "旧标题周报",
      date: "2026-12-11",
      createdAt: 1,
      seriesId: "ser-a",
      recurrence: { kind: "weekly", weekdays: [5] },
    },
    {
      id: "s-legacy",
      title: "历史无 seriesId",
      date: "2026-12-08",
      createdAt: 2,
      recurrence: { kind: "daily" },
    },
  ];

  assert.equal(
    hasPendingRecurringSchedule(scheduled, "改名后的周报", "其他项目", { kind: "daily" }, "2026-12-07", "ser-a"),
    true,
  );
  assert.equal(
    hasPendingRecurringSchedule(scheduled, "旧标题周报", undefined, { kind: "weekly", weekdays: [5] }, "2026-12-07", "ser-b"),
    false,
  );
  assert.equal(
    hasPendingRecurringSchedule(scheduled, "历史无 seriesId", undefined, { kind: "daily" }, "2026-12-07", "ser-new"),
    true,
  );

  const plan = planNextOccurrence(
    {
      title: "09:00 晨会",
      recurrence: { kind: "daily", remaining: 3 },
      seriesId: "ser-standup",
      timeOfDay: "09:00",
    },
    [],
    "2026-12-07",
  );
  assert.deepEqual(plan, {
    title: "09:00 晨会",
    date: "2026-12-08",
    seriesId: "ser-standup",
    timeOfDay: "09:00",
    tags: { priority: undefined, color: undefined, recurrence: { kind: "daily", remaining: 2 } },
  });

  const leftPlans = recurrencesLeftBehind(
    [
      { id: "a", title: "同一标题", completed: false, createdAt: 1, seriesId: "ser-1", recurrence: { kind: "daily" } },
      { id: "b", title: "同一标题", completed: false, createdAt: 2, seriesId: "ser-2", recurrence: { kind: "daily" } },
    ],
    [],
    "2026-12-07",
  );
  assert.equal(leftPlans.length, 2);
  assert.deepEqual(
    leftPlans.map((entry) => entry.seriesId),
    ["ser-1", "ser-2"],
  );
});

test("todoStore adopts Rust-derived updatedFields while preserving newer pending local edits", async () => {
  let releaseFirst;
  let callCount = 0;
  const base = {
    date: "2026-12-07",
    todos: [{ id: "t1", title: "写日报", completed: false, createdAt: 1, recurrence: { kind: "daily" } }],
    scheduled: [],
    archives: [],
    dailyNote: "",
    activeTodoId: null,
  };
  const spawned = {
    ...base,
    todos: [{ id: "t1", title: "写日报", completed: true, createdAt: 1, seriesId: "t1", recurrence: { kind: "daily" } }],
    scheduled: [{ id: "s1", title: "写日报", date: "2026-12-08", createdAt: 2, seriesId: "t1", recurrence: { kind: "daily" } }],
  };
  const writer = () => {
    callCount += 1;
    if (callCount === 1) {
      return new Promise((resolve) => {
        releaseFirst = () =>
          resolve({
            revision: 2,
            conflicts: [],
            updatedFields: ["todos", "scheduled"],
            data: spawned,
          });
      });
    }
    return Promise.resolve({ revision: 3, conflicts: [], data: null });
  };
  switchToTodoFile(base, 1, writer);
  const adopted = [];
  const stop = subscribeTodoFile((_, changed) => adopted.push([...changed].sort()));

  queueTodoChange({
    todos: [{ id: "t1", title: "写日报", completed: true, createdAt: 1, recurrence: { kind: "daily" } }],
  });
  queueTodoChange({
    todos: [
      { id: "t1", title: "写日报", completed: true, createdAt: 1, recurrence: { kind: "daily" } },
      { id: "t2", title: "顺手新增", completed: false, createdAt: 3 },
    ],
  });
  releaseFirst();
  await new Promise((resolve) => setTimeout(resolve, 20));

  assert.equal(todoFileData().scheduled.length, 1);
  assert.equal(todoFileData().scheduled[0].seriesId, "t1");
  assert.equal(todoFileData().todos.length, 2);
  assert.deepEqual(adopted[0], ["scheduled"]);
  stop();
});
