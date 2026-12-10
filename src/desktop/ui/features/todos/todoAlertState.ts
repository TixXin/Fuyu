import { diffDays } from "./deadline.ts";
import { resolveTodoTime } from "./leadingTime.ts";
import { addDays, isDateString } from "./schedule.ts";
import type { TodoPrefs, TodoReminderAlertLevel, TodoReminderStage } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import { scheduledTodoTimeMs } from "./useTodoTimedReminders.ts";

export type StagedReminderPrefs = Pick<
  TodoPrefs,
  | "timedReminderEnabled"
  | "timedApproachingMinutes"
  | "timedOverdueMinutes"
  | "deadlineReminderEnabled"
  | "deadlineApproachingDays"
  | "deadlineOverdueDays"
  | "approachingAlertLevel"
  | "dueAlertLevel"
  | "overdueAlertLevel"
> & {
  dayStartHour?: number;
};

export type TodoAlertState =
  | {
      kind: "timed";
      stage: TodoReminderStage;
      level: Exclude<TodoReminderAlertLevel, "off">;
      timeKey: string;
      scheduledMs: number;
      minutesDelta: number;
    }
  | {
      kind: "deadline";
      stage: TodoReminderStage;
      level: Exclude<TodoReminderAlertLevel, "off">;
      deadline: string;
      daysLeft: number;
    };

function dayStartBoundary(dayStartHour: number | undefined): number {
  return Number.isFinite(dayStartHour) ? Math.max(0, Math.min(23, Math.trunc(dayStartHour ?? 0))) : 0;
}

export function logicalTodoTimeMs(date: string, hours: number, minutes: number, dayStartHour?: number): number | null {
  if (hours >= dayStartBoundary(dayStartHour) || !isDateString(date)) return scheduledTodoTimeMs(date, hours, minutes);
  return scheduledTodoTimeMs(addDays(date, 1), hours, minutes);
}

export function stageRank(stage: TodoReminderStage): number {
  if (stage === "overdue") return 3;
  if (stage === "due") return 2;
  return 1;
}

export function alertLevelForStage(prefs: StagedReminderPrefs, stage: TodoReminderStage): TodoReminderAlertLevel {
  if (stage === "approaching") return prefs.approachingAlertLevel;
  if (stage === "due") return prefs.dueAlertLevel;
  return prefs.overdueAlertLevel;
}

export function evaluateTimedAlert(
  todo: Pick<TodoItem, "title" | "completed" | "timeOfDay">,
  today: string,
  nowMs: number,
  prefs: StagedReminderPrefs,
): Extract<TodoAlertState, { kind: "timed" }> | null {
  if (!prefs.timedReminderEnabled || todo.completed || !isDateString(today)) return null;
  const parsed = resolveTodoTime(todo);
  if (!parsed) return null;
  const scheduledMs = logicalTodoTimeMs(today, parsed.hours, parsed.minutes, prefs.dayStartHour);
  if (scheduledMs === null) return null;
  const approachingStartMs = scheduledMs - prefs.timedApproachingMinutes * 60_000;
  const overdueStartMs = scheduledMs + prefs.timedOverdueMinutes * 60_000;
  let stage: TodoReminderStage | null = null;
  let minutesDelta = 0;
  if (nowMs >= overdueStartMs) {
    stage = "overdue";
    minutesDelta = Math.max(1, Math.floor((nowMs - scheduledMs) / 60_000));
  } else if (nowMs >= scheduledMs) {
    stage = "due";
  } else if (nowMs >= approachingStartMs) {
    stage = "approaching";
    minutesDelta = Math.max(1, Math.ceil((scheduledMs - nowMs) / 60_000));
  }
  if (!stage) return null;
  const level = alertLevelForStage(prefs, stage);
  if (level === "off") return null;
  return { kind: "timed", stage, level, timeKey: parsed.timeKey, scheduledMs, minutesDelta };
}

export function evaluateDeadlineAlert(
  todo: Pick<TodoItem, "completed" | "deadline">,
  today: string,
  prefs: StagedReminderPrefs,
): Extract<TodoAlertState, { kind: "deadline" }> | null {
  if (!prefs.deadlineReminderEnabled || todo.completed || !isDateString(today) || !isDateString(todo.deadline)) {
    return null;
  }
  const daysLeft = diffDays(today, todo.deadline);
  let stage: TodoReminderStage | null = null;
  if (daysLeft <= -prefs.deadlineOverdueDays) stage = "overdue";
  else if (daysLeft === 0) stage = "due";
  else if (daysLeft > 0 && daysLeft <= prefs.deadlineApproachingDays) stage = "approaching";
  if (!stage) return null;
  const level = alertLevelForStage(prefs, stage);
  if (level === "off") return null;
  return { kind: "deadline", stage, level, deadline: todo.deadline, daysLeft };
}

export function resolveTodoAlertState(
  todo: Pick<TodoItem, "title" | "completed" | "deadline" | "timeOfDay">,
  {
    today,
    nowMs,
    prefs,
    includeTimed = true,
  }: { today: string; nowMs: number; prefs: StagedReminderPrefs; includeTimed?: boolean },
): TodoAlertState | null {
  if (todo.completed) return null;
  const timed = includeTimed ? evaluateTimedAlert(todo, today, nowMs, prefs) : null;
  const deadline = evaluateDeadlineAlert(todo, today, prefs);
  if (!timed) return deadline;
  if (!deadline) return timed;
  return stageRank(deadline.stage) > stageRank(timed.stage) ? deadline : timed;
}

export function highestTodoAlertStage(
  todos: readonly Pick<TodoItem, "title" | "completed" | "deadline" | "timeOfDay">[],
  options: { today: string; nowMs: number; prefs: StagedReminderPrefs; includeTimed?: boolean },
): TodoReminderStage | null {
  let best: TodoReminderStage | null = null;
  for (const todo of todos) {
    const state = resolveTodoAlertState(todo, options);
    if (!state) continue;
    if (!best || stageRank(state.stage) > stageRank(best)) {
      best = state.stage;
      if (best === "overdue") return best;
    }
  }
  return best;
}

export function nextTodoAlertBoundaryMs(
  todos: readonly Pick<TodoItem, "title" | "completed" | "timeOfDay">[],
  today: string,
  nowMs: number,
  prefs: StagedReminderPrefs,
): number | null {
  if (!prefs.timedReminderEnabled || !isDateString(today)) return null;
  if (
    prefs.approachingAlertLevel === "off" &&
    prefs.dueAlertLevel === "off" &&
    prefs.overdueAlertLevel === "off"
  ) {
    return null;
  }
  let nextMs: number | null = null;
  for (const todo of todos) {
    if (todo.completed) continue;
    const parsed = resolveTodoTime(todo);
    if (!parsed) continue;
    const scheduledMs = logicalTodoTimeMs(today, parsed.hours, parsed.minutes, prefs.dayStartHour);
    if (scheduledMs === null) continue;
    const boundaries = [
      scheduledMs - prefs.timedApproachingMinutes * 60_000,
      scheduledMs,
      scheduledMs + prefs.timedOverdueMinutes * 60_000,
    ];
    for (const candidate of boundaries) {
      if (candidate > nowMs && (nextMs === null || candidate < nextMs)) nextMs = candidate;
    }
  }
  return nextMs;
}

export function nextLogicalDayBoundaryMs(nowMs: number, dayStartHour = 0): number {
  const boundaryHour = dayStartBoundary(dayStartHour);
  const now = new Date(nowMs);
  const todayBoundary = new Date(now.getFullYear(), now.getMonth(), now.getDate(), boundaryHour, 0, 0, 0);
  if (todayBoundary.getTime() > nowMs) return todayBoundary.getTime();
  const tomorrowBoundary = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, boundaryHour, 0, 0, 0);
  return Math.max(nowMs + 1_000, tomorrowBoundary.getTime());
}
