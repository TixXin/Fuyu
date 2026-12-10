import assert from "node:assert/strict";
import test from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client/window-services";
import { remindersV1 } from "@fuyu/plugin-services";
import { readIslandReminder } from "../../../src/desktop/ui/features/timer/reminderParams.ts";
import {
  completeIslandReminder,
  dismissIslandReminder,
  getIslandReminders,
  pushIslandReminder,
  snoozeIslandReminder,
} from "../../../src/desktop/ui/features/timer/reminders.ts";
import { normalizeTodoTime, parseLeadingTodoTime, withLeadingTodoTime } from "../../../src/desktop/ui/features/todos/leadingTime.ts";
import { normalizeTodo } from "../../../src/desktop/ui/features/todos/normalize.ts";
import { nextOccurrenceDate, recurrencesLeftBehind } from "../../../src/desktop/ui/features/todos/recurrence.ts";
import { readTags, withTags } from "../../../src/desktop/ui/features/todos/tags.ts";
import {
  collectDueTimedTodoReminders,
  dispatchTimedTodoReminders,
  scheduledTodoTimeMs,
} from "../../../src/desktop/ui/features/todos/useTodoTimedReminders.ts";

const todo = (overrides) => ({ id: "t", title: "晨会", completed: false, createdAt: 1, ...overrides });

const remindersAt = (date, todos, hours, minutes, leadMinutes = 0) =>
  collectDueTimedTodoReminders({
    date,
    todos,
    nowMs: scheduledTodoTimeMs(date, hours, minutes),
    bootedAtMs: scheduledTodoTimeMs(date, 0, 0),
    seen: new Set(),
    leadMinutes,
  });

test("normalizeTodoTime pads hours and rejects out of range clocks", () => {
  assert.equal(normalizeTodoTime("9:00"), "09:00");
  assert.equal(normalizeTodoTime("21：30"), "21:30");
  assert.equal(normalizeTodoTime(" 07:05 "), "07:05");
  assert.equal(normalizeTodoTime("24:00"), null);
  assert.equal(normalizeTodoTime("9:60"), null);
  assert.equal(normalizeTodoTime("9"), null);
  assert.equal(normalizeTodoTime(""), null);
});

test("withLeadingTodoTime adds, replaces and clears the time at the start of the title", () => {
  assert.equal(withLeadingTodoTime("晨会", "9:00"), "09:00 晨会");
  assert.equal(withLeadingTodoTime("09:00 晨会", "10:30"), "10:30 晨会");
  assert.equal(withLeadingTodoTime("9：30-10：00 晨会同步", "14:00"), "14:00 晨会同步");
  assert.equal(withLeadingTodoTime("09:00 晨会", undefined), "晨会");
  assert.equal(withLeadingTodoTime("晨会", undefined), "晨会");
  assert.equal(withLeadingTodoTime("下午 15:00 回电话", "9:00"), "09:00 下午 15:00 回电话");
  assert.equal(withLeadingTodoTime("09:00 晨会", "25:00"), "09:00 晨会");
});

test("withTags writes the time into the title and never stores a time field", () => {
  const base = todo({ recurrence: { kind: "daily" }, priority: "high" });
  const timed = withTags(base, { time: "09:00" });
  assert.deepEqual(timed, { ...base, title: "09:00 晨会" });
  assert.equal("time" in timed, false);
  assert.deepEqual(readTags(timed), { priority: "high", recurrence: { kind: "daily" } });
  assert.equal(withTags(timed, { time: "18:00" }).title, "18:00 晨会");
  const cleared = withTags(timed, { time: undefined });
  assert.equal(cleared.title, "晨会");
  assert.deepEqual(cleared.recurrence, { kind: "daily" });
  assert.equal(withTags(timed, { color: "blue" }).title, "09:00 晨会");
});

test("old todos without a time still normalize and keep their tags", () => {
  const old = normalizeTodo({ id: "o", title: "背单词", completed: false, createdAt: 1, recurrence: { kind: "daily" } });
  assert.equal(old.title, "背单词");
  assert.deepEqual(old.recurrence, { kind: "daily" });
  assert.equal(parseLeadingTodoTime(old.title), null);
});

test("a daily 9:00 todo's next occurrence keeps the time and reminds at 9:00 with the lead", () => {
  const today = withTags(todo({ recurrence: { kind: "daily" } }), { time: "9:00" });
  const [plan] = recurrencesLeftBehind([today], [], "2026-12-04");
  assert.deepEqual({ title: plan.title, date: plan.date }, { title: "09:00 晨会", date: "2026-12-05" });
  const tomorrow = [{ id: "n", title: plan.title, completed: false }];
  assert.deepEqual(remindersAt("2026-12-05", tomorrow, 8, 50, 5), []);
  const due = remindersAt("2026-12-05", tomorrow, 8, 55, 5);
  assert.equal(due.length, 1);
  assert.equal(due[0].id, "todos:2026-12-05:n:09:00");
  assert.equal(remindersAt("2026-12-05", tomorrow, 9, 0).length, 1);
});

test("changing or clearing the time moves or drops the reminder of the next occurrence", () => {
  const today = withTags(todo({ recurrence: { kind: "weekly" } }), { time: "09:00" });
  const moved = withTags(today, { time: "10:15" });
  const [plan] = recurrencesLeftBehind([moved], [], "2026-12-04");
  assert.deepEqual({ title: plan.title, date: plan.date }, { title: "10:15 晨会", date: "2026-12-11" });
  const next = [{ id: "n", title: plan.title, completed: false }];
  assert.deepEqual(remindersAt("2026-12-11", next, 9, 0), []);
  assert.equal(remindersAt("2026-12-11", next, 10, 15)[0]?.id, "todos:2026-12-11:n:10:15");
  const [plain] = recurrencesLeftBehind([withTags(moved, { time: undefined })], [], "2026-12-04");
  assert.equal(plain.title, "晨会");
  assert.deepEqual(remindersAt("2026-12-11", [{ id: "n", title: plain.title, completed: false }], 10, 15), []);
});

test("a plain non-recurring todo can set, change and clear a leading time with withTags", () => {
  const base = todo({ priority: "medium" });
  const timed = withTags(base, { time: "14:00" });
  assert.deepEqual(timed, { ...base, title: "14:00 晨会" });
  assert.equal("recurrence" in timed, false);
  assert.equal(withTags(timed, { time: "16:30" }).title, "16:30 晨会");
  assert.equal(withTags(timed, { time: undefined }).title, "晨会");
});

test("timed todo reminders carry an internal completion callback without exposing it on reminders/v1", async () => {
  for (const entry of getIslandReminders()) dismissIslandReminder(entry.id);

  assert.deepEqual(
    readIslandReminder({ id: "ext:1", source: "ext", icon: "bell", title: "External", onComplete: () => {} }),
    { id: "ext:1", source: "ext", icon: "bell", title: "External" },
  );

  const date = "2026-12-04";
  const services = createWindowServices();
  services.provide(
    remindersV1,
    {
      push: (params) => {
        const reminder = readIslandReminder(params);
        if (!reminder) throw new Error("bad reminder");
        pushIslandReminder(reminder);
        return { shown: true };
      },
    },
    { owner: "timer" },
  );

  let todos = [
    todo({ id: "plain", title: "09:00 交报销单" }),
    todo({ id: "daily", title: "09:00 晨会", recurrence: { kind: "daily" } }),
  ];
  const scheduled = [];
  const completeTodo = (todoId) => {
    const target = todos.find((item) => item.id === todoId);
    if (!target || target.completed) return;
    todos = todos.map((item) => (item.id === todoId ? { ...item, completed: true } : item));
    if (target.recurrence) {
      scheduled.push({
        title: target.title,
        date: nextOccurrenceDate(date, target.recurrence),
        recurrence: target.recurrence,
      });
    }
  };

  const due = dispatchTimedTodoReminders({
    services,
    date,
    todos,
    nowMs: scheduledTodoTimeMs(date, 9, 0),
    bootedAtMs: scheduledTodoTimeMs(date, 8, 0),
    seen: new Set(),
    onCompleteTodo: completeTodo,
  });
  assert.equal(due.length, 2);
  assert.equal("onComplete" in due[0], false);
  await new Promise((resolve) => setTimeout(resolve, 10));

  assert.equal(getIslandReminders().length, 2);
  assert.equal(typeof getIslandReminders()[0]?.onComplete, "function");

  let snoozeSavedFn = null;
  const origSetTimeout = globalThis.setTimeout;
  globalThis.setTimeout = (fn) => {
    snoozeSavedFn = fn;
    return 1;
  };
  try {
    snoozeIslandReminder(due[0].id);
    assert.equal(getIslandReminders().length, 1);
    snoozeSavedFn();
    assert.equal(getIslandReminders().length, 2);
    assert.equal(typeof getIslandReminders()[1]?.onComplete, "function");
  } finally {
    globalThis.setTimeout = origSetTimeout;
  }

  completeIslandReminder(due[0].id);
  assert.equal(todos.find((item) => item.id === "plain")?.completed, true);
  assert.deepEqual(scheduled, []);
  assert.equal(getIslandReminders().length, 1);

  completeIslandReminder(due[1].id);
  assert.equal(todos.find((item) => item.id === "daily")?.completed, true);
  assert.deepEqual(scheduled, [{ title: "09:00 晨会", date: "2026-12-05", recurrence: { kind: "daily" } }]);
  assert.equal(getIslandReminders().length, 0);
});
