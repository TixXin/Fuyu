import assert from "node:assert/strict";
import test from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client";
import { remindersV1 } from "@fuyu/plugin-services";
import { BACKUP_KEYS } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";
import { resolveTodoTime } from "../../../src/desktop/ui/features/todos/leadingTime.ts";
import { nextTodoReminderWakeMs, runTodoReminderCycle } from "../../../src/desktop/ui/features/todos/reminderScheduler.ts";
import { createReminderSeenStore } from "../../../src/desktop/ui/features/todos/reminderSeenStore.ts";
import {
  nextTodoAlertBoundaryMs,
  resolveTodoAlertState,
  todoTimedCorrelationKey,
} from "../../../src/desktop/ui/features/todos/stagedReminders.ts";
import { TODO_REMINDER_SEEN_STORAGE_KEY } from "../../../src/desktop/ui/features/todos/storage.ts";
import { todoTagHoverLines, withTags } from "../../../src/desktop/ui/features/todos/tags.ts";
import { normalizeTodoPrefs } from "../../../src/desktop/ui/features/todos/todoPrefs.ts";
import { scheduledTodoTimeMs } from "../../../src/desktop/ui/features/todos/useTodoTimedReminders.ts";

const TEXT = {
  ahead: (minutes) => `${minutes} 分钟后`,
  dueNow: "时间到了",
  overdueMinutes: (minutes) => `已超时 ${minutes} 分钟`,
  deadlineToday: "待办今天截止",
  deadlineTomorrow: "待办明天截止",
  deadlineApproaching: (days) => `待办还有 ${days} 天截止`,
  deadlineOverdue: (days) => `待办已逾期 ${days} 天`,
};

const HOVER_TEXT = {
  priority: { high: "高", medium: "中", low: "低" },
  color: { red: "红", orange: "橙", yellow: "黄", green: "绿", blue: "蓝", purple: "紫" },
  recurrence: {
    daily: "每天",
    workdays: "工作日",
    weekly: "每周",
    monthly: "每月",
    yearly: "每年",
    lunarYearly: "农历每年",
  },
  recurrenceEvery: {
    daily: (n) => `每${n}天`,
    workdays: (n) => `每${n}工作日`,
    weekly: (n) => `每${n}周`,
    monthly: (n) => `每${n}月`,
    yearly: (n) => `每${n}年`,
    lunarYearly: (n) => `每${n}农历年`,
  },
  hoverColor: (c) => c,
  hoverTime: (t) => `时间 ${t}`,
  hoverDeadline: (d) => `截止 ${d}`,
};

function makeServices() {
  const services = createWindowServices();
  const pushed = [];
  services.provide(
    remindersV1,
    {
      push: (reminder) => {
        pushed.push(reminder);
        return { shown: true };
      },
    },
    { owner: "timer" },
  );
  return { services, pushed };
}

test("resolveTodoTime bridges structured timeOfDay with legacy leading title time and keeps withTags consistent", () => {
  assert.deepEqual(resolveTodoTime({ title: "提交上线单", timeOfDay: "14:30" }), {
    hours: 14,
    minutes: 30,
    timeKey: "14:30",
    label: "提交上线单",
  });
  assert.deepEqual(resolveTodoTime({ title: "09:00 晨会", timeOfDay: "09:30" }), {
    hours: 9,
    minutes: 30,
    timeKey: "09:30",
    label: "晨会",
  });
  assert.deepEqual(resolveTodoTime({ title: "15:00 旧数据待办" }), {
    hours: 15,
    minutes: 0,
    timeKey: "15:00",
    label: "旧数据待办",
  });
  assert.equal(resolveTodoTime({ title: "无时间待办", timeOfDay: "25:99" }), null);

  const structured = { id: "t1", title: "14:30 提交上线单", timeOfDay: "14:30", priority: "high" };
  const updated = withTags(structured, { time: "16:00" });
  assert.equal(updated.title, "16:00 提交上线单");
  assert.equal(updated.timeOfDay, "16:00");
  const cleared = withTags(updated, { time: undefined });
  assert.equal(cleared.title, "提交上线单");
  assert.equal("timeOfDay" in cleared, false);

  const lines = todoTagHoverLines({ title: "提交上线单", timeOfDay: "14:30", priority: "high" }, HOVER_TEXT);
  assert.deepEqual(
    lines.map((line) => line.text),
    ["高", "时间 14:30"],
  );
});

test("dayStartHour > 0 maps post-midnight todo times and wrap-up into the next calendar day cleanly", () => {
  const prefs = normalizeTodoPrefs({
    dayStartHour: 4,
    timedReminderEnabled: true,
    timedApproachingMinutes: 15,
    timedOverdueMinutes: 15,
    approachingAlertLevel: "weak",
    dueAlertLevel: "strong",
    overdueAlertLevel: "weak",
    wrapUpReminderEnabled: true,
    wrapUpReminderTime: "02:00",
  });
  const todo = { id: "night-1", title: "发布热修", timeOfDay: "01:30", completed: false };

  const targetMs = scheduledTodoTimeMs("2026-12-06", 1, 30, 4);
  const expectedMs = new Date(2026, 11, 7, 1, 30, 0, 0).getTime();
  assert.equal(targetMs, expectedMs);

  const at0100 = new Date(2026, 11, 7, 1, 0, 0, 0).getTime();
  const at0115 = new Date(2026, 11, 7, 1, 15, 0, 0).getTime();
  const at0130 = new Date(2026, 11, 7, 1, 30, 0, 0).getTime();
  const at0145 = new Date(2026, 11, 7, 1, 45, 0, 0).getTime();
  const at0200 = new Date(2026, 11, 7, 2, 0, 0, 0).getTime();

  assert.equal(nextTodoAlertBoundaryMs([todo], "2026-12-06", at0100, prefs), at0115);
  assert.equal(resolveTodoAlertState(todo, { today: "2026-12-06", nowMs: at0115, prefs })?.stage, "approaching");
  assert.equal(resolveTodoAlertState(todo, { today: "2026-12-06", nowMs: at0130, prefs })?.stage, "due");
  assert.equal(resolveTodoAlertState(todo, { today: "2026-12-06", nowMs: at0145, prefs })?.stage, "overdue");

  assert.equal(nextTodoReminderWakeMs({ todos: [todo], logicalDate: "2026-12-06", nowMs: at0100, prefs }), at0115);
  assert.equal(nextTodoReminderWakeMs({ todos: [todo], logicalDate: "2026-12-06", nowMs: at0145, prefs }), at0200);

  const { services, pushed } = makeServices();
  const seenStore = createReminderSeenStore({ read: () => null, write: () => undefined });
  const firstRun = runTodoReminderCycle({
    services,
    currentTodoDate: "2026-12-06",
    todos: [todo],
    nowMs: at0130,
    bootedAtMs: at0100,
    wrapUpArmedAtMs: at0100,
    prefs,
    seenStore,
    text: TEXT,
    wrapUpTitle: (n) => `还有 ${n} 件`,
  });
  assert.equal(firstRun.staged.length, 1);
  assert.equal(firstRun.wrapUp, null);

  const secondRun = runTodoReminderCycle({
    services,
    currentTodoDate: "2026-12-06",
    todos: [todo],
    nowMs: at0200,
    bootedAtMs: at0100,
    wrapUpArmedAtMs: at0100,
    prefs,
    seenStore,
    text: TEXT,
    wrapUpTitle: (n) => `还有 ${n} 件`,
  });
  assert.equal(secondRun.staged.length, 0);
  assert.equal(secondRun.wrapUp?.title, "还有 1 件");
  assert.equal(pushed.length, 2);
});

test("persistent reminder seen ring prevents re-firing across WebView reload, prunes old days, and stays out of backup", () => {
  assert.equal(BACKUP_KEYS.includes(TODO_REMINDER_SEEN_STORAGE_KEY), false);

  let persisted = null;
  const makeStore = () =>
    createReminderSeenStore({
      read: () => persisted,
      write: (value) => {
        persisted = JSON.parse(JSON.stringify(value));
      },
    });

  const prefs = normalizeTodoPrefs({
    timedReminderEnabled: true,
    deadlineReminderEnabled: true,
    approachingAlertLevel: "weak",
    dueAlertLevel: "strong",
    overdueAlertLevel: "weak",
    wrapUpReminderEnabled: true,
    wrapUpReminderTime: "18:00",
  });
  const todos = [
    { id: "e1", title: "15:00 回电话", completed: false, deadline: "2026-12-06" },
  ];
  const at0900 = scheduledTodoTimeMs("2026-12-06", 9, 0);
  const at1500 = scheduledTodoTimeMs("2026-12-06", 15, 0);

  const beforeReload = makeStore();
  const desktop = [];
  const { services: s1, pushed: p1 } = makeServices();
  runTodoReminderCycle({
    services: s1,
    currentTodoDate: "2026-12-06",
    todos,
    nowMs: at1500,
    bootedAtMs: at0900,
    wrapUpArmedAtMs: at0900,
    prefs,
    seenStore: beforeReload,
    text: TEXT,
    wrapUpTitle: (n) => `${n} open`,
    notifyDesktop: (tag, title, body) => desktop.push({ tag, title, body }),
  });
  assert.equal(p1.length, 2);
  assert.equal(desktop.length, 2);

  const afterReload = makeStore();
  const { services: s2, pushed: p2 } = makeServices();
  const desktopAfterReload = [];
  runTodoReminderCycle({
    services: s2,
    currentTodoDate: "2026-12-06",
    todos,
    nowMs: at1500 + 30_000,
    bootedAtMs: at1500 + 25_000,
    wrapUpArmedAtMs: at1500 + 25_000,
    prefs,
    seenStore: afterReload,
    text: TEXT,
    wrapUpTitle: (n) => `${n} open`,
    notifyDesktop: (tag, title, body) => desktopAfterReload.push({ tag, title, body }),
  });
  assert.equal(p2.length, 0);
  assert.equal(desktopAfterReload.length, 0);

  afterReload.prune("2026-12-08");
  assert.deepEqual(afterReload.snapshot().days, {});

  const brokenStore = createReminderSeenStore({
    read: () => {
      throw new Error("storage blocked");
    },
    write: () => {
      throw new Error("quota exceeded");
    },
  });
  brokenStore.add("2026-12-06", "k1");
  assert.equal(brokenStore.has("2026-12-06", "k1"), true);
});

test("scheduler suppresses desktop notify in DND, guards stale pre-rollover day, and exposes calendar correlation key", () => {
  const prefs = normalizeTodoPrefs({
    timedReminderEnabled: true,
    dueAlertLevel: "strong",
    wrapUpReminderEnabled: true,
    wrapUpReminderTime: "18:00",
  });
  const todo = { id: "entity-1", title: "15:00 对齐会议", completed: false };
  const at0900 = scheduledTodoTimeMs("2026-12-06", 9, 0);
  const at1500 = scheduledTodoTimeMs("2026-12-06", 15, 0);

  const { services, pushed } = makeServices();
  const desktop = [];
  runTodoReminderCycle({
    services,
    currentTodoDate: "2026-12-06",
    todos: [todo],
    nowMs: at1500,
    bootedAtMs: at0900,
    wrapUpArmedAtMs: at0900,
    prefs,
    seenStore: createReminderSeenStore({ read: () => null, write: () => undefined }),
    text: TEXT,
    wrapUpTitle: (n) => `${n} open`,
    doNotDisturb: true,
    notifyDesktop: (tag, title, body) => desktop.push({ tag, title, body }),
  });
  assert.equal(pushed.length, 1);
  assert.equal(desktop.length, 0);

  const nextDay1500 = scheduledTodoTimeMs("2026-12-07", 15, 0);
  const { services: staleServices, pushed: stalePushed } = makeServices();
  const staleRes = runTodoReminderCycle({
    services: staleServices,
    currentTodoDate: "2026-12-06",
    todos: [todo],
    nowMs: nextDay1500,
    bootedAtMs: at0900,
    wrapUpArmedAtMs: at0900,
    prefs,
    seenStore: createReminderSeenStore({ read: () => null, write: () => undefined }),
    text: TEXT,
    wrapUpTitle: (n) => `${n} open`,
  });
  assert.equal(staleRes.staged.length, 0);
  assert.equal(staleRes.wrapUp, null);
  assert.equal(stalePushed.length, 0);

  assert.equal(todoTimedCorrelationKey("2026-12-06", "entity-1", "15:00"), "todo-timed:2026-12-06:entity-1:15:00");
});
