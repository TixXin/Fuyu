import { useEffect, useRef } from "react";
import type { WindowServices } from "@fuyu/plugin-base/client/window-services";
import { remindersV1, type Reminder } from "@fuyu/plugin-services";
import { withReminderComplete } from "../../lib/reminderComplete.ts";
import { windowServices } from "../plugin-kernel/services.ts";
import { parseLeadingTodoTime } from "./leadingTime.ts";
import type { TodoItem } from "./types.ts";

export const TIMED_TODO_REMINDER_SOURCE = "todos";
export const TIMED_REMINDER_WINDOW_MS = 5 * 60_000;
export const TIMED_REMINDER_STARTUP_GRACE_MS = 2 * 60_000;
const POLL_INTERVAL_MS = 15_000;

const remindedTimedTodos = new Set<string>();

export function scheduledTodoTimeMs(date: string, hours: number, minutes: number): number | null {
  const parts = date.split("-");
  if (parts.length !== 3) return null;
  const [year, month, day] = parts.map(Number);
  if (!Number.isInteger(year) || !Number.isInteger(month) || !Number.isInteger(day)) return null;
  const target = new Date(year, month - 1, day, hours, minutes, 0, 0);
  if (target.getFullYear() !== year || target.getMonth() !== month - 1 || target.getDate() !== day) {
    return null;
  }
  return target.getTime();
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
  leadMinutes = 0,
  aheadText,
  onCompleteTodo,
}: {
  date: string;
  todos: readonly Pick<TodoItem, "id" | "title" | "completed">[];
  nowMs: number;
  bootedAtMs: number;
  seen: Set<string>;
} & TimedReminderLead): Reminder[] {
  const leadMs = Math.max(0, leadMinutes) * 60_000;
  const due: Reminder[] = [];
  for (const todo of todos) {
    if (todo.completed) continue;
    const parsed = parseLeadingTodoTime(todo.title);
    if (!parsed) continue;
    const scheduledMs = scheduledTodoTimeMs(date, parsed.hours, parsed.minutes);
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

export function useTodoTimedReminders({
  enabled,
  date,
  todos,
  leadMinutes = 0,
  aheadText,
  onCompleteTodo,
}: {
  enabled: boolean;
  date: string;
  todos: readonly TodoItem[];
} & TimedReminderLead) {
  const bootedAtRef = useRef<number | null>(null);
  if (bootedAtRef.current === null) {
    bootedAtRef.current = Date.now();
  }
  const onCompleteRef = useRef(onCompleteTodo);
  onCompleteRef.current = onCompleteTodo;
  const hasComplete = Boolean(onCompleteTodo);

  useEffect(() => {
    if (!enabled) return;
    const bootedAtMs = bootedAtRef.current ?? Date.now();
    const complete = hasComplete ? (todoId: string) => onCompleteRef.current?.(todoId) : undefined;
    const check = () => {
      dispatchTimedTodoReminders({ date, todos, nowMs: Date.now(), bootedAtMs, leadMinutes, aheadText, onCompleteTodo: complete });
    };
    check();
    const unwatch = windowServices.watch(check);
    const interval = window.setInterval(check, POLL_INTERVAL_MS);
    window.addEventListener("focus", check);
    return () => {
      unwatch();
      window.clearInterval(interval);
      window.removeEventListener("focus", check);
    };
  }, [aheadText, date, enabled, hasComplete, leadMinutes, todos]);
}
