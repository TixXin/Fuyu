import type { WindowServices } from "@fuyu/plugin-base/client/window-services";
import type { Reminder } from "@fuyu/plugin-services";
import type { ReminderSeenStore } from "./reminderSeenStore.ts";
import { isDateString } from "./schedule.ts";
import {
  dispatchStagedTodoReminders,
  nextLogicalDayBoundaryMs,
  nextTodoAlertBoundaryMs,
  type StagedReminderEntry,
  type StagedReminderText,
} from "./stagedReminders.ts";
import { getLogicalTodoDate, parseClockTime, type TodoPrefs } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import { scheduledTodoTimeMs } from "./useTodoTimedReminders.ts";
import { dispatchWrapUpReminder } from "./useTodoWrapUpReminder.ts";

export function hasStagedPopupStage(prefs: TodoPrefs): boolean {
  const hasStrongOrLegacyBanner =
    prefs.approachingAlertLevel === "strong" ||
    prefs.dueAlertLevel === "strong" ||
    prefs.overdueAlertLevel === "strong" ||
    (prefs.deadlineReminderEnabled &&
      prefs.approachingAlertLevel !== "off" &&
      prefs.deadlineReminder !== "sameDay" &&
      Boolean(prefs.deadlineApproachingBanner));
  return hasStrongOrLegacyBanner && (prefs.timedReminderEnabled || prefs.deadlineReminderEnabled);
}

export function hasActiveTodoReminders(prefs: TodoPrefs): boolean {
  return hasStagedPopupStage(prefs) || prefs.wrapUpReminderEnabled;
}

export function nextTodoReminderWakeMs({
  todos,
  logicalDate,
  nowMs,
  prefs,
}: {
  todos: readonly Pick<TodoItem, "title" | "completed" | "timeOfDay">[];
  logicalDate: string;
  nowMs: number;
  prefs: TodoPrefs;
}): number {
  const dayBoundary = nextLogicalDayBoundaryMs(nowMs, prefs.dayStartHour);
  let wakeAt = dayBoundary;

  if (isDateString(logicalDate) && prefs.timedReminderEnabled) {
    const hasStrongTimed =
      prefs.approachingAlertLevel === "strong" ||
      prefs.dueAlertLevel === "strong" ||
      prefs.overdueAlertLevel === "strong";
    if (hasStrongTimed) {
      const nextBoundary = nextTodoAlertBoundaryMs(todos, logicalDate, nowMs, prefs);
      if (nextBoundary !== null && nextBoundary > nowMs) {
        wakeAt = Math.min(wakeAt, nextBoundary);
      }
    }
  }

  if (isDateString(logicalDate) && prefs.wrapUpReminderEnabled) {
    const clock = parseClockTime(prefs.wrapUpReminderTime);
    if (clock) {
      const targetMs = scheduledTodoTimeMs(logicalDate, clock.hours, clock.minutes, prefs.dayStartHour);
      if (targetMs !== null && targetMs > nowMs) {
        wakeAt = Math.min(wakeAt, targetMs);
      }
    }
  }

  return wakeAt;
}

export function runTodoReminderCycle({
  services,
  currentTodoDate,
  todos,
  nowMs,
  bootedAtMs,
  wrapUpArmedAtMs,
  prefs,
  seenStore,
  text,
  wrapUpTitle,
  onCompleteTodo,
  doNotDisturb = false,
  notifyDesktop,
}: {
  services: Pick<WindowServices, "get" | "has">;
  currentTodoDate: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed" | "deadline" | "timeOfDay">[];
  nowMs: number;
  bootedAtMs: number;
  wrapUpArmedAtMs: number;
  prefs: TodoPrefs;
  seenStore: ReminderSeenStore;
  text: StagedReminderText;
  wrapUpTitle: (openCount: number) => string;
  onCompleteTodo?: (todoId: string) => void;
  doNotDisturb?: boolean;
  notifyDesktop?: (tag: string, title: string, body: string) => void;
}): { staged: StagedReminderEntry[]; wrapUp: Reminder | null; nextWakeMs: number } {
  const liveLogicalDate = getLogicalTodoDate(new Date(nowMs), prefs.dayStartHour);
  seenStore.prune(liveLogicalDate);
  const isCurrentLogicalDay = currentTodoDate === liveLogicalDate;
  const seenForDate = seenStore.forDate(currentTodoDate);

  let staged: StagedReminderEntry[] = [];
  if (hasStagedPopupStage(prefs)) {
    const effectivePrefs = isCurrentLogicalDay ? prefs : { ...prefs, timedReminderEnabled: false };
    staged = dispatchStagedTodoReminders({
      services,
      date: currentTodoDate,
      todos,
      nowMs,
      bootedAtMs,
      prefs: effectivePrefs,
      timedSeen: seenForDate,
      deadlineSeen: seenForDate,
      text,
      onCompleteTodo,
      doNotDisturb,
      notifyDesktop,
    });
  }

  let wrapUp: Reminder | null = null;
  if (prefs.wrapUpReminderEnabled && isCurrentLogicalDay) {
    wrapUp = dispatchWrapUpReminder({
      services,
      date: currentTodoDate,
      time: prefs.wrapUpReminderTime,
      todos,
      nowMs,
      armedAtMs: wrapUpArmedAtMs,
      dayStartHour: prefs.dayStartHour,
      seen: seenForDate,
      title: wrapUpTitle,
    });
  }

  const nextWakeMs = nextTodoReminderWakeMs({
    todos,
    logicalDate: isCurrentLogicalDay ? currentTodoDate : liveLogicalDate,
    nowMs,
    prefs,
  });

  return { staged, wrapUp, nextWakeMs };
}
