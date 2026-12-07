import { useEffect, useMemo, useState } from "react";
import { parseLeadingTodoTime } from "./leadingTime.ts";
import { nextTodoAlertBoundaryMs, type StagedReminderPrefs } from "./stagedReminders.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";

const MAX_TIMEOUT_MS = 2_147_483_647;

export function useTodoAlertNow(
  todos: readonly Pick<TodoItem, "title" | "completed">[],
  currentDate: string,
  prefs: StagedReminderPrefs & { dayStartHour?: number },
  granularity: "boundary" | "minute",
): { nowMs: number; includeTimed: boolean } {
  const [tick, setTick] = useState(() => Date.now());
  const nowMs = tick;
  const logicalToday = getLogicalTodoDate(new Date(nowMs), prefs.dayStartHour ?? 0);
  const includeTimed = currentDate === logicalToday;

  const hasTimedTodos = useMemo(() => {
    if (!includeTimed || !prefs.timedReminderEnabled) return false;
    if (
      prefs.approachingAlertLevel === "off" &&
      prefs.dueAlertLevel === "off" &&
      prefs.overdueAlertLevel === "off"
    ) {
      return false;
    }
    return todos.some((todo) => !todo.completed && parseLeadingTodoTime(todo.title) !== null);
  }, [
    includeTimed,
    prefs.approachingAlertLevel,
    prefs.dueAlertLevel,
    prefs.overdueAlertLevel,
    prefs.timedReminderEnabled,
    todos,
  ]);

  useEffect(() => {
    if (!hasTimedTodos) return;
    let timerId: number | null = null;
    const schedule = () => {
      const current = Date.now();
      let delayMs: number | null = null;
      if (granularity === "minute") {
        delayMs = 60_000 - (current % 60_000) + 50;
      } else {
        const nextBoundary = nextTodoAlertBoundaryMs(todos, currentDate, current, prefs);
        if (nextBoundary !== null) {
          delayMs = Math.max(50, Math.min(MAX_TIMEOUT_MS, nextBoundary - current + 50));
        }
      }
      if (delayMs === null) return;
      timerId = window.setTimeout(() => {
        setTick(Date.now());
        schedule();
      }, delayMs);
    };
    schedule();
    return () => {
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [currentDate, granularity, hasTimedTodos, prefs, todos]);

  return { nowMs, includeTimed };
}
