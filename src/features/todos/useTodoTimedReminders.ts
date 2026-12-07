import type { WindowServices } from "@fuyu/plugin-base/client/window-services";
import { remindersV1, type Reminder } from "@fuyu/plugin-services";
import { withReminderComplete } from "../../lib/reminderComplete.ts";
import { windowServices } from "../plugin-kernel/services.ts";
import { resolveTodoTime } from "./leadingTime.ts";
import type { TodoItem } from "./types.ts";

export const TIMED_TODO_REMINDER_SOURCE = "todos";
export const TIMED_REMINDER_WINDOW_MS = 5 * 60_000;
export const TIMED_REMINDER_STARTUP_GRACE_MS = 2 * 60_000;

const remindedTimedTodos = new Set<string>();

export function scheduledTodoTimeMs(date: string, hours: number, minutes: number, dayStartHour = 0): number | null {
  const parts = date.split("-");
  if (parts.length !== 3) return null;
  const [year, month, day] = parts.map(Number);
  if (!Number.isInteger(year) || !Number.isInteger(month) || !Number.isInteger(day)) return null;
  const anchor = new Date(year, month - 1, day, 0, 0, 0, 0);
  if (anchor.getFullYear() !== year || anchor.getMonth() !== month - 1 || anchor.getDate() !== day) {
    return null;
  }
  const boundaryHour = Number.isFinite(dayStartHour) ? Math.max(0, Math.min(23, Math.trunc(dayStartHour))) : 0;
  const dayOffset = boundaryHour > 0 && hours < boundaryHour ? 1 : 0;
  return new Date(year, month - 1, day + dayOffset, hours, minutes, 0, 0).getTime();
}

export function timedTodoReminderKey(date: string, todoId: string, timeKey: string): string {
  return `${TIMED_TODO_REMINDER_SOURCE}:${date}:${todoId}:${timeKey}`;
}

export type TimedReminderLead = {
  leadMinutes?: number;
  aheadText?: (minutes: number) => string;
  onCompleteTodo?: (todoId: string) => void;
};

export function collectDueTimedTodoReminders({
  date,
  todos,
  nowMs,
  bootedAtMs,
  seen,
  dayStartHour = 0,
  leadMinutes = 0,
  aheadText,
  onCompleteTodo,
}: {
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed" | "timeOfDay">[];
  nowMs: number;
  bootedAtMs: number;
  seen: Set<string>;
  dayStartHour?: number;
} & TimedReminderLead): Reminder[] {
  const leadMs = Math.max(0, leadMinutes) * 60_000;
  const due: Reminder[] = [];
  for (const todo of todos) {
    if (todo.completed) continue;
    const parsed = resolveTodoTime(todo);
    if (!parsed) continue;
    const scheduledMs = scheduledTodoTimeMs(date, parsed.hours, parsed.minutes, dayStartHour);
    if (scheduledMs === null) continue;
    const key = timedTodoReminderKey(date, todo.id, parsed.timeKey);
    if (seen.has(key)) continue;
    if (scheduledMs < bootedAtMs - TIMED_REMINDER_STARTUP_GRACE_MS) {
      seen.add(key);
      continue;
    }
    if (nowMs >= scheduledMs - leadMs && nowMs < scheduledMs + TIMED_REMINDER_WINDOW_MS) {
      seen.add(key);
      const minutesAhead = Math.ceil((scheduledMs - nowMs) / 60_000);
      const reminder: Reminder = {
        id: key,
        source: TIMED_TODO_REMINDER_SOURCE,
        icon: "bell",
        title: todo.title,
        ...(minutesAhead > 0 && aheadText ? { detail: aheadText(minutesAhead) } : {}),
        snoozable: true,
      };
      due.push(withReminderComplete(reminder, onCompleteTodo ? () => onCompleteTodo(todo.id) : undefined));
    }
  }
  return due;
}

export function dispatchTimedTodoReminders({
  services = windowServices,
  date,
  todos,
  nowMs = Date.now(),
  bootedAtMs,
  seen = remindedTimedTodos,
  leadMinutes,
  aheadText,
  onCompleteTodo,
}: {
  services?: Pick<WindowServices, "get" | "has">;
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed">[];
  nowMs?: number;
  bootedAtMs: number;
  seen?: Set<string>;
} & TimedReminderLead): Reminder[] {
  if (!services.has(remindersV1.name)) return [];
  const due = collectDueTimedTodoReminders({ date, todos, nowMs, bootedAtMs, seen, leadMinutes, aheadText, onCompleteTodo });
  for (const reminder of due) {
    void services.get(remindersV1).push(reminder).catch(() => undefined);
  }
  return due;
}
