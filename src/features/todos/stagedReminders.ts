import type { WindowServices } from "@fuyu/plugin-base/client/window-services";
import { remindersV1, type Reminder } from "@fuyu/plugin-services";
import { withReminderComplete } from "../../lib/reminderComplete.ts";
import { DEADLINE_REMINDER_SOURCE } from "./deadline.ts";
import { resolveTodoTime } from "./leadingTime.ts";
import { isDateString } from "./schedule.ts";
import {
  alertLevelForStage,
  evaluateDeadlineAlert,
  highestTodoAlertStage,
  nextLogicalDayBoundaryMs,
  nextTodoAlertBoundaryMs,
  resolveTodoAlertState,
  type StagedReminderPrefs,
  type TodoAlertState,
} from "./todoAlertState.ts";
import type { TodoReminderStage } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import {
  TIMED_REMINDER_STARTUP_GRACE_MS,
  TIMED_REMINDER_WINDOW_MS,
  TIMED_TODO_REMINDER_SOURCE,
  scheduledTodoTimeMs,
} from "./useTodoTimedReminders.ts";

export {
  alertLevelForStage,
  highestTodoAlertStage,
  nextLogicalDayBoundaryMs,
  nextTodoAlertBoundaryMs,
  resolveTodoAlertState,
  type StagedReminderPrefs,
  type TodoAlertState,
};

export type StagedReminderText = {
  ahead: (minutes: number) => string;
  dueNow: string;
  overdueMinutes: (minutes: number) => string;
  deadlineToday: string;
  deadlineTomorrow: string;
  deadlineApproaching: (days: number) => string;
  deadlineOverdue: (days: number) => string;
};

export type StagedReminderEntry = {
  stage: TodoReminderStage;
  reminder: Reminder;
  desktopTitle: string;
  desktopBody: string;
  desktopNotify?: boolean;
};

export function todoNotificationTag(key: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < key.length; index += 1) {
    hash ^= key.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  const hex = (hash >>> 0).toString(16).padStart(8, "0");
  const suffix = key.replace(/[^a-zA-Z0-9:_-]/gu, "").slice(-40);
  return `todo:${hex}:${suffix}`.slice(0, 64);
}

export function stagedTimedReminderKey(
  date: string,
  todoId: string,
  timeKey: string,
  stage: TodoReminderStage,
): string {
  return `${TIMED_TODO_REMINDER_SOURCE}:${date}:${todoId}:${timeKey}:${stage}`;
}

export function todoTimedCorrelationKey(logicalDate: string, entityId: string, timeKey: string): string {
  return `todo-timed:${logicalDate}:${entityId}:${timeKey}`;
}

export function stagedDeadlineReminderKey(
  today: string,
  todoId: string,
  deadline: string,
  stage: TodoReminderStage,
): string {
  return `${DEADLINE_REMINDER_SOURCE}:${today}:${todoId}:${deadline}:${stage}`;
}

export function collectStagedTimedReminders({
  date,
  todos,
  nowMs,
  bootedAtMs,
  prefs,
  seen,
  text,
  onCompleteTodo,
}: {
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed" | "timeOfDay">[];
  nowMs: number;
  bootedAtMs: number;
  prefs: StagedReminderPrefs;
  seen: { has(key: string): boolean; add(key: string): unknown };
  text: StagedReminderText;
  onCompleteTodo?: (todoId: string) => void;
}): StagedReminderEntry[] {
  if (!prefs.timedReminderEnabled || !isDateString(date)) return [];
  const entries: StagedReminderEntry[] = [];
  const stages: readonly TodoReminderStage[] = ["approaching", "due", "overdue"];
  const dayStartHour = prefs.dayStartHour ?? 0;

  for (const todo of todos) {
    if (todo.completed) continue;
    const parsed = resolveTodoTime(todo);
    if (!parsed) continue;
    const scheduledMs = scheduledTodoTimeMs(date, parsed.hours, parsed.minutes, dayStartHour);
    if (scheduledMs === null) continue;
    const approachingStartMs = scheduledMs - prefs.timedApproachingMinutes * 60_000;
    const overdueStartMs = scheduledMs + prefs.timedOverdueMinutes * 60_000;

    for (const stage of stages) {
      if (alertLevelForStage(prefs, stage) !== "strong") continue;
      const key = stagedTimedReminderKey(date, todo.id, parsed.timeKey, stage);
      if (seen.has(key)) continue;

      const stageStartMs =
        stage === "approaching" ? approachingStartMs : stage === "due" ? scheduledMs : overdueStartMs;
      const stageEndMs =
        stage === "approaching"
          ? scheduledMs
          : stage === "due"
            ? prefs.overdueAlertLevel === "strong"
              ? Math.min(overdueStartMs, scheduledMs + TIMED_REMINDER_WINDOW_MS)
              : scheduledMs + TIMED_REMINDER_WINDOW_MS
            : overdueStartMs + TIMED_REMINDER_WINDOW_MS;
      const graceAnchorMs = stage === "overdue" ? overdueStartMs : scheduledMs;

      if (graceAnchorMs < bootedAtMs - TIMED_REMINDER_STARTUP_GRACE_MS) {
        seen.add(key);
        continue;
      }
      if (nowMs < stageStartMs || nowMs >= stageEndMs) continue;

      seen.add(key);
      const detail =
        stage === "approaching"
          ? text.ahead(Math.max(1, Math.ceil((scheduledMs - nowMs) / 60_000)))
          : stage === "due"
            ? text.dueNow
            : text.overdueMinutes(Math.max(1, Math.floor((nowMs - scheduledMs) / 60_000)));
      const base: Reminder = {
        id: key,
        source: TIMED_TODO_REMINDER_SOURCE,
        icon: "bell",
        title: todo.title,
        detail,
        snoozable: true,
      };
      const reminder = withReminderComplete(base, onCompleteTodo ? () => onCompleteTodo(todo.id) : undefined);
      entries.push({ stage, reminder, desktopTitle: detail, desktopBody: todo.title });
    }
  }
  return entries;
}

export function collectStagedDeadlineReminders({
  date,
  todos,
  prefs,
  seen,
  text,
  onCompleteTodo,
}: {
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed" | "deadline">[];
  prefs: StagedReminderPrefs;
  seen: { has(key: string): boolean; add(key: string): unknown };
  text: StagedReminderText;
  onCompleteTodo?: (todoId: string) => void;
}): StagedReminderEntry[] {
  if (!prefs.deadlineReminderEnabled || !isDateString(date)) return [];
  const entries: StagedReminderEntry[] = [];
  for (const todo of todos) {
    const state = evaluateDeadlineAlert(todo, date, prefs);
    if (!state) continue;
    const legacyBannerOnly =
      state.stage === "approaching" &&
      state.level === "weak" &&
      Boolean(prefs.deadlineApproachingBanner) &&
      prefs.deadlineReminder !== "sameDay";
    const blockedByLegacySameDay = state.stage === "approaching" && prefs.deadlineReminder === "sameDay";
    if (blockedByLegacySameDay || (state.level !== "strong" && !legacyBannerOnly)) continue;
    const key = stagedDeadlineReminderKey(date, todo.id, state.deadline, state.stage);
    if (seen.has(key)) continue;
    seen.add(key);
    const title =
      state.stage === "due"
        ? text.deadlineToday
        : state.stage === "approaching"
          ? state.daysLeft === 1
            ? text.deadlineTomorrow
            : text.deadlineApproaching(state.daysLeft)
          : text.deadlineOverdue(-state.daysLeft);
    const base: Reminder = {
      id: key,
      source: DEADLINE_REMINDER_SOURCE,
      icon: "bell",
      title,
      detail: todo.title,
      snoozable: true,
    };
    const reminder = withReminderComplete(base, onCompleteTodo ? () => onCompleteTodo(todo.id) : undefined);
    entries.push({
      stage: state.stage,
      reminder,
      desktopTitle: title,
      desktopBody: todo.title,
      desktopNotify: !legacyBannerOnly,
    });
  }
  return entries;
}

export function dispatchStagedTodoReminders({
  services,
  date,
  todos,
  nowMs = Date.now(),
  bootedAtMs,
  prefs,
  timedSeen,
  deadlineSeen,
  text,
  onCompleteTodo,
  doNotDisturb = false,
  notifyDesktop,
}: {
  services: Pick<WindowServices, "get" | "has">;
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed" | "deadline" | "timeOfDay">[];
  nowMs?: number;
  bootedAtMs: number;
  prefs: StagedReminderPrefs;
  timedSeen: { has(key: string): boolean; add(key: string): unknown };
  deadlineSeen: { has(key: string): boolean; add(key: string): unknown };
  text: StagedReminderText;
  onCompleteTodo?: (todoId: string) => void;
  doNotDisturb?: boolean;
  notifyDesktop?: (tag: string, title: string, body: string) => void;
}): StagedReminderEntry[] {
  if (!services.has(remindersV1.name)) return [];
  const timed = collectStagedTimedReminders({
    date,
    todos,
    nowMs,
    bootedAtMs,
    prefs,
    seen: timedSeen,
    text,
    onCompleteTodo,
  });
  const deadlines = collectStagedDeadlineReminders({
    date,
    todos,
    prefs,
    seen: deadlineSeen,
    text,
    onCompleteTodo,
  });
  const combined = [...timed, ...deadlines];
  for (const entry of combined) {
    void services.get(remindersV1).push(entry.reminder).catch(() => undefined);
    if (!doNotDisturb && entry.desktopNotify !== false && notifyDesktop) {
      notifyDesktop(todoNotificationTag(entry.reminder.id), entry.desktopTitle, entry.desktopBody);
    }
  }
  return combined;
}
