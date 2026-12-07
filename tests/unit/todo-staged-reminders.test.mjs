import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client";
import { remindersV1 } from "@fuyu/plugin-services";
import { formatDeadlineBadge } from "../../src/features/todos/deadline.ts";
import {
  collectStagedDeadlineReminders,
  collectStagedTimedReminders,
  dispatchStagedTodoReminders,
  highestTodoAlertStage,
  nextTodoAlertBoundaryMs,
  resolveTodoAlertState,
  todoNotificationTag,
} from "../../src/features/todos/stagedReminders.ts";
import { DEFAULT_TODO_PREFS, normalizeTodoPrefs } from "../../src/features/todos/todoPrefs.ts";
import { scheduledTodoTimeMs } from "../../src/features/todos/useTodoTimedReminders.ts";

const DATE = "2026-12-06";
const at = (hours, minutes = 0) => scheduledTodoTimeMs(DATE, hours, minutes);
const TEXT = {
  ahead: (minutes) => `${minutes} 分钟后`,
  dueNow: "时间到了",
  overdueMinutes: (minutes) => `已超时 ${minutes} 分钟`,
  deadlineToday: "待办今天截止",
  deadlineTomorrow: "待办明天截止",
  deadlineApproaching: (days) => `待办还有 ${days} 天截止`,
  deadlineOverdue: (days) => `待办已逾期 ${days} 天`,
};

test("staged reminder prefs normalize thresholds, alert levels, and legacy lead/deadline settings", () => {
  assert.equal(DEFAULT_TODO_PREFS.timedApproachingMinutes, 15);
  assert.equal(DEFAULT_TODO_PREFS.timedOverdueMinutes, 15);
  assert.equal(DEFAULT_TODO_PREFS.deadlineReminderEnabled, true);
  assert.equal(DEFAULT_TODO_PREFS.deadlineApproachingDays, 1);
  assert.equal(DEFAULT_TODO_PREFS.deadlineOverdueDays, 1);
  assert.equal(DEFAULT_TODO_PREFS.approachingAlertLevel, "weak");
  assert.equal(DEFAULT_TODO_PREFS.dueAlertLevel, "strong");
  assert.equal(DEFAULT_TODO_PREFS.overdueAlertLevel, "weak");

  const legacyLead = normalizeTodoPrefs({ timedReminderLeadMinutes: 10 });
  assert.equal(legacyLead.timedApproachingMinutes, 10);
  assert.equal(legacyLead.approachingAlertLevel, "strong");

  const legacyDeadlineOff = normalizeTodoPrefs({ deadlineReminder: "off" });
  assert.equal(legacyDeadlineOff.deadlineReminderEnabled, false);

  const custom = normalizeTodoPrefs({
    timedApproachingMinutes: 30,
    timedOverdueMinutes: 60,
    deadlineReminderEnabled: true,
    deadlineApproachingDays: 3,
    deadlineOverdueDays: 2,
    approachingAlertLevel: "strong",
    dueAlertLevel: "weak",
    overdueAlertLevel: "strong",
  });
  assert.equal(custom.timedApproachingMinutes, 30);
  assert.equal(custom.timedOverdueMinutes, 60);
  assert.equal(custom.deadlineApproachingDays, 3);
  assert.equal(custom.deadlineOverdueDays, 2);
  assert.equal(custom.approachingAlertLevel, "strong");
  assert.equal(custom.dueAlertLevel, "weak");
  assert.equal(custom.overdueAlertLevel, "strong");

  const invalid = normalizeTodoPrefs({
    timedApproachingMinutes: 12,
    timedOverdueMinutes: -5,
    deadlineApproachingDays: 4,
    deadlineOverdueDays: 99,
    approachingAlertLevel: "loud",
    dueAlertLevel: 123,
    overdueAlertLevel: null,
  });
  assert.equal(invalid.timedApproachingMinutes, 15);
  assert.equal(invalid.timedOverdueMinutes, 15);
  assert.equal(invalid.deadlineApproachingDays, 1);
  assert.equal(invalid.deadlineOverdueDays, 1);
  assert.equal(invalid.approachingAlertLevel, "weak");
  assert.equal(invalid.dueAlertLevel, "strong");
  assert.equal(invalid.overdueAlertLevel, "weak");
});

test("resolveTodoAlertState and nextTodoAlertBoundaryMs track approaching, due, and overdue stages", () => {
  const prefs = normalizeTodoPrefs({
    timedApproachingMinutes: 15,
    timedOverdueMinutes: 30,
    deadlineApproachingDays: 3,
    deadlineOverdueDays: 2,
    approachingAlertLevel: "weak",
    dueAlertLevel: "strong",
    overdueAlertLevel: "weak",
  });
  const timedTodo = { id: "t1", title: "15:00 回电话", completed: false };

  assert.equal(resolveTodoAlertState(timedTodo, { today: DATE, nowMs: at(14, 44) + 59_000, prefs }), null);
  assert.equal(nextTodoAlertBoundaryMs([timedTodo], DATE, at(14, 0), prefs), at(14, 45));

  const approaching = resolveTodoAlertState(timedTodo, { today: DATE, nowMs: at(14, 45), prefs });
  assert.equal(approaching?.kind, "timed");
  assert.equal(approaching?.stage, "approaching");
  assert.equal(approaching?.level, "weak");
  assert.equal(nextTodoAlertBoundaryMs([timedTodo], DATE, at(14, 45), prefs), at(15, 0));

  const due = resolveTodoAlertState(timedTodo, { today: DATE, nowMs: at(15, 0), prefs });
  assert.equal(due?.stage, "due");
  assert.equal(due?.level, "strong");
  assert.equal(nextTodoAlertBoundaryMs([timedTodo], DATE, at(15, 0), prefs), at(15, 30));

  const overdue = resolveTodoAlertState(timedTodo, { today: DATE, nowMs: at(15, 30), prefs });
  assert.equal(overdue?.stage, "overdue");
  assert.equal(overdue?.level, "weak");
  assert.equal(nextTodoAlertBoundaryMs([timedTodo], DATE, at(15, 30), prefs), null);

  assert.equal(resolveTodoAlertState({ ...timedTodo, completed: true }, { today: DATE, nowMs: at(15, 20), prefs }), null);

  const offApproaching = normalizeTodoPrefs({ ...prefs, approachingAlertLevel: "off" });
  assert.equal(resolveTodoAlertState(timedTodo, { today: DATE, nowMs: at(14, 50), prefs: offApproaching }), null);

  const deadlineTodo = { id: "d1", title: "提交材料", completed: false, deadline: "2026-12-10" };
  assert.equal(resolveTodoAlertState(deadlineTodo, { today: "2026-12-06", nowMs: at(10), prefs, includeTimed: false }), null);
  assert.equal(resolveTodoAlertState(deadlineTodo, { today: "2026-12-07", nowMs: at(10), prefs, includeTimed: false })?.stage, "approaching");
  assert.equal(resolveTodoAlertState(deadlineTodo, { today: "2026-12-10", nowMs: at(10), prefs, includeTimed: false })?.stage, "due");
  assert.equal(resolveTodoAlertState(deadlineTodo, { today: "2026-12-11", nowMs: at(10), prefs, includeTimed: false }), null);
  assert.equal(resolveTodoAlertState(deadlineTodo, { today: "2026-12-12", nowMs: at(10), prefs, includeTimed: false })?.stage, "overdue");

  const badge = formatDeadlineBadge("2026-12-09", "2026-12-06", "zh-CN", {
    dueToday: "今天截止",
    dueTomorrow: "明天截止",
    dueOn: (d) => `${d}截止`,
    overdue: (n) => `逾期 ${n} 天`,
  }, 3);
  assert.equal(badge?.tone, "soon");

  assert.equal(
    highestTodoAlertStage(
      [
        { id: "a", title: "15:00 回电话", completed: false },
        { id: "b", title: "报销", completed: false, deadline: "2026-12-01" },
      ],
      { today: DATE, nowMs: at(14, 50), prefs },
    ),
    "overdue",
  );
});

test("strong alerts fire independently at approaching, due, and overdue while weak alerts stay silent", async () => {
  const allStrong = normalizeTodoPrefs({
    timedApproachingMinutes: 15,
    timedOverdueMinutes: 10,
    deadlineApproachingDays: 2,
    deadlineOverdueDays: 1,
    approachingAlertLevel: "strong",
    dueAlertLevel: "strong",
    overdueAlertLevel: "strong",
  });
  const call = { id: "call", title: "15:00 回电话", completed: false };
  const seen = new Set();
  const check = (nowMs) =>
    collectStagedTimedReminders({
      date: DATE,
      todos: [call],
      nowMs,
      bootedAtMs: at(9),
      prefs: allStrong,
      seen,
      text: TEXT,
    });

  assert.equal(check(at(14, 44)).length, 0);
  const step1 = check(at(14, 45));
  assert.equal(step1.length, 1);
  assert.equal(step1[0].stage, "approaching");
  assert.equal(step1[0].reminder.detail, "15 分钟后");
  assert.equal(check(at(14, 50)).length, 0);

  const step2 = check(at(15, 0));
  assert.equal(step2.length, 1);
  assert.equal(step2[0].stage, "due");
  assert.equal(step2[0].reminder.detail, "时间到了");
  assert.equal(check(at(15, 5)).length, 0);

  const step3 = check(at(15, 10));
  assert.equal(step3.length, 1);
  assert.equal(step3[0].stage, "overdue");
  assert.equal(step3[0].reminder.detail, "已超时 10 分钟");
  assert.equal(check(at(15, 12)).length, 0);

  const allWeak = normalizeTodoPrefs({
    ...allStrong,
    approachingAlertLevel: "weak",
    dueAlertLevel: "weak",
    overdueAlertLevel: "weak",
  });
  assert.equal(
    collectStagedTimedReminders({
      date: DATE,
      todos: [call],
      nowMs: at(15, 0),
      bootedAtMs: at(9),
      prefs: allWeak,
      seen: new Set(),
      text: TEXT,
    }).length,
    0,
  );

  const lateBoot = collectStagedTimedReminders({
    date: DATE,
    todos: [call],
    nowMs: at(16, 0),
    bootedAtMs: at(16, 0),
    prefs: allStrong,
    seen: new Set(),
    text: TEXT,
  });
  assert.equal(lateBoot.length, 0);

  const deadlineSeen = new Set();
  const deadlines = [
    { id: "d-soon", title: "订车票", completed: false, deadline: "2026-12-08" },
    { id: "d-due", title: "交周报", completed: false, deadline: "2026-12-06" },
    { id: "d-over", title: "补发票", completed: false, deadline: "2026-12-04" },
  ];
  const pickedDeadlines = collectStagedDeadlineReminders({
    date: DATE,
    todos: deadlines,
    prefs: allStrong,
    seen: deadlineSeen,
    text: TEXT,
  });
  assert.deepEqual(
    pickedDeadlines.map((entry) => [entry.stage, entry.reminder.title, entry.reminder.detail]),
    [
      ["approaching", "待办还有 2 天截止", "订车票"],
      ["due", "待办今天截止", "交周报"],
      ["overdue", "待办已逾期 2 天", "补发票"],
    ],
  );
  assert.equal(
    collectStagedDeadlineReminders({ date: DATE, todos: deadlines, prefs: allStrong, seen: deadlineSeen, text: TEXT }).length,
    0,
  );

  const services = createWindowServices();
  const pushed = [];
  const desktopNotified = [];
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

  dispatchStagedTodoReminders({
    services,
    date: DATE,
    todos: [call, { id: "d-over", title: "补发票", completed: false, deadline: "2026-12-05" }],
    nowMs: at(15, 0),
    bootedAtMs: at(9),
    prefs: allStrong,
    timedSeen: new Set(),
    deadlineSeen: new Set(),
    text: TEXT,
    notifyDesktop: (tag, title, body) => {
      desktopNotified.push({ tag, title, body });
    },
  });

  assert.equal(pushed.length, 2);
  assert.equal(desktopNotified.length, 2);
  assert.ok(desktopNotified.every((item) => item.tag.startsWith("todo:") && item.tag.length <= 64));
  assert.equal(todoNotificationTag("todos:2026-12-06:very-long-id-" + "x".repeat(80)).length <= 64, true);

  const dndNotified = [];
  dispatchStagedTodoReminders({
    services,
    date: DATE,
    todos: [call],
    nowMs: at(15, 0),
    bootedAtMs: at(9),
    prefs: allStrong,
    timedSeen: new Set(),
    deadlineSeen: new Set(),
    text: TEXT,
    doNotDisturb: true,
    notifyDesktop: (tag, title, body) => {
      dndNotified.push({ tag, title, body });
    },
  });
  assert.equal(dndNotified.length, 0);
});

test("legacy timedReminderLeadMinutes and deadlineReminder migrate without losing dayBefore banners or doubling timed alerts", () => {
  const legacyLead = normalizeTodoPrefs({ timedReminderLeadMinutes: 10 });
  assert.equal(legacyLead.approachingAlertLevel, "strong");
  assert.equal(legacyLead.dueAlertLevel, "weak");
  const timedSeen = new Set();
  const call = { id: "call", title: "15:00 回电话", completed: false };
  assert.equal(
    collectStagedTimedReminders({ date: DATE, todos: [call], nowMs: at(14, 50), bootedAtMs: at(9), prefs: legacyLead, seen: timedSeen, text: TEXT }).length,
    1,
  );
  assert.equal(
    collectStagedTimedReminders({ date: DATE, todos: [call], nowMs: at(15, 0), bootedAtMs: at(9), prefs: legacyLead, seen: timedSeen, text: TEXT }).length,
    0,
  );

  const legacyDayBefore = normalizeTodoPrefs(normalizeTodoPrefs({ deadlineReminder: "dayBefore" }));
  const services = createWindowServices();
  const banners = [];
  const desktop = [];
  services.provide(remindersV1, { push: (reminder) => { banners.push(reminder); return { shown: true }; } }, { owner: "timer" });
  dispatchStagedTodoReminders({
    services,
    date: DATE,
    todos: [call, { id: "tmr", title: "续费域名", completed: false, deadline: "2026-12-07" }],
    nowMs: at(14, 50),
    bootedAtMs: at(9),
    prefs: legacyDayBefore,
    timedSeen: new Set(),
    deadlineSeen: new Set(),
    text: TEXT,
    notifyDesktop: (tag, title, body) => desktop.push({ tag, title, body }),
  });
  assert.equal(banners.length, 1);
  assert.equal(banners[0].title, "待办明天截止");
  assert.equal(desktop.length, 0);

  const legacySameDayWithLead = normalizeTodoPrefs({ timedReminderLeadMinutes: 10, deadlineReminder: "sameDay" });
  assert.equal(
    collectStagedDeadlineReminders({
      date: DATE,
      todos: [{ id: "tmr", title: "续费域名", completed: false, deadline: "2026-12-07" }],
      prefs: legacySameDayWithLead,
      seen: new Set(),
      text: TEXT,
    }).length,
    0,
  );

  const whatsNew = JSON.parse(readFileSync(new URL("../../src/windows/settings/whatsNewIndex.json", import.meta.url), "utf8"));
  assert.equal(
    whatsNew.entries.some((entry) => entry.page === "todosReminders" && entry.since === "0.3.14-beta.3" && entry["zh-CN"]?.title === "截止日提醒"),
    true,
  );
});
