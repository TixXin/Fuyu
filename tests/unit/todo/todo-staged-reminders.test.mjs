import assert from "node:assert/strict";
import test from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client";
import { remindersV1 } from "@fuyu/plugin-services";
import { formatDeadlineBadge } from "../../../src/desktop/ui/features/todos/deadline.ts";
import {
  collectStagedDeadlineReminders,
  collectStagedTimedReminders,
  dispatchStagedTodoReminders,
  highestTodoAlertStage,
  nextTodoAlertBoundaryMs,
  resolveTodoAlertState,
  todoNotificationTag,
} from "../../../src/desktop/ui/features/todos/stagedReminders.ts";
import { DEFAULT_TODO_PREFS, normalizeTodoPrefs } from "../../../src/desktop/ui/features/todos/todoPrefs.ts";
import { scheduledTodoTimeMs } from "../../../src/desktop/ui/features/todos/useTodoTimedReminders.ts";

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
});

const VISIBLE_REMINDER_FIELDS = [
  "timedReminderEnabled",
  "timedApproachingMinutes",
  "timedOverdueMinutes",
  "deadlineReminderEnabled",
  "deadlineApproachingDays",
  "deadlineOverdueDays",
  "approachingAlertLevel",
  "dueAlertLevel",
  "overdueAlertLevel",
];

function remindersFor(prefs, nowMs, todos) {
  const services = createWindowServices();
  const banners = [];
  const desktop = [];
  services.provide(remindersV1, { push: (reminder) => { banners.push(reminder.title); return { shown: true }; } }, { owner: "timer" });
  dispatchStagedTodoReminders({
    services,
    date: DATE,
    todos,
    nowMs,
    bootedAtMs: at(9),
    prefs,
    timedSeen: new Set(),
    deadlineSeen: new Set(),
    text: TEXT,
    notifyDesktop: (tag, title) => desktop.push(title),
  });
  return { banners, desktop };
}

test("legacy reminder settings behave exactly as the migrated settings page shows them, before and after a save", () => {
  const legacyLead = normalizeTodoPrefs({ timedReminderLeadMinutes: 10 });
  assert.equal(legacyLead.approachingAlertLevel, "strong");
  assert.equal(legacyLead.dueAlertLevel, "weak");
  assert.equal(legacyLead.timedApproachingMinutes, 10);

  const call = { id: "call", title: "15:00 回电话", completed: false };
  const domain = { id: "tmr", title: "续费域名", completed: false, deadline: "2026-12-07" };
  const report = { id: "far", title: "交年报", completed: false, deadline: "2026-12-09" };
  const legacyBlobs = [
    { deadlineReminder: "dayBefore" },
    { deadlineReminder: "sameDay" },
    { deadlineReminder: "off" },
    { timedReminderLeadMinutes: 10, deadlineReminder: "sameDay" },
    { timedReminderLeadMinutes: 10, deadlineReminder: "dayBefore" },
  ];
  for (const blob of legacyBlobs) {
    const migrated = normalizeTodoPrefs(blob);
    const shown = normalizeTodoPrefs(Object.fromEntries(VISIBLE_REMINDER_FIELDS.map((key) => [key, migrated[key]])));
    const savedAfterEdit = normalizeTodoPrefs({ ...migrated, completionSound: false, deadlineApproachingDays: 3 });
    const shownAfterEdit = normalizeTodoPrefs({ ...shown, deadlineApproachingDays: 3 });
    for (const nowMs of [at(14, 50), at(15, 0)]) {
      assert.deepEqual(remindersFor(migrated, nowMs, [call, domain]), remindersFor(shown, nowMs, [call, domain]), JSON.stringify(blob));
      assert.deepEqual(
        remindersFor(savedAfterEdit, nowMs, [call, domain, report]),
        remindersFor(shownAfterEdit, nowMs, [call, domain, report]),
        `${JSON.stringify(blob)} after saving another todo setting`,
      );
    }
  }

  const dayBefore = remindersFor(normalizeTodoPrefs({ deadlineReminder: "dayBefore" }), at(14, 50), [domain]);
  assert.deepEqual(dayBefore, { banners: [], desktop: [] });
  const sameDayWithLead = remindersFor(normalizeTodoPrefs({ timedReminderLeadMinutes: 10, deadlineReminder: "sameDay" }), at(14, 50), [domain]);
  assert.deepEqual(sameDayWithLead, { banners: ["待办明天截止"], desktop: ["待办明天截止"] });
});

test("with a 4 am day start, a 01:30 task added late in the evening belongs to the coming night", () => {
  const prefs = normalizeTodoPrefs({
    dayStartHour: 4,
    timedApproachingMinutes: 15,
    timedOverdueMinutes: 15,
    approachingAlertLevel: "weak",
    dueAlertLevel: "strong",
    overdueAlertLevel: "weak",
  });
  const release = { id: "rel", title: "01:30 发版", completed: false };
  const evening = scheduledTodoTimeMs(DATE, 23, 0);
  const night = (hours, minutes) => scheduledTodoTimeMs("2026-12-07", hours, minutes);

  assert.equal(resolveTodoAlertState(release, { today: DATE, nowMs: evening, prefs }), null);
  assert.equal(nextTodoAlertBoundaryMs([release], DATE, evening, prefs), night(1, 15));
  assert.equal(resolveTodoAlertState(release, { today: DATE, nowMs: night(1, 20), prefs })?.stage, "approaching");

  const seen = new Set();
  const collect = (nowMs) =>
    collectStagedTimedReminders({ date: DATE, todos: [release], nowMs, bootedAtMs: evening, prefs, seen, text: TEXT });
  assert.equal(collect(evening).length, 0);
  const due = collect(night(1, 30));
  assert.equal(due.length, 1);
  assert.equal(due[0].stage, "due");

  const morning = { id: "am", title: "09:00 晨会", completed: false };
  assert.equal(resolveTodoAlertState(morning, { today: DATE, nowMs: scheduledTodoTimeMs(DATE, 9, 0), prefs })?.stage, "due");
});
