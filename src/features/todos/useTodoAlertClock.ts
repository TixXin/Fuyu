import { useEffect, useMemo, useRef, useState } from "react";
import { parseLeadingTodoTime } from "./leadingTime.ts";
import {
  nextLogicalDayBoundaryMs,
  nextTodoAlertBoundaryMs,
  type StagedReminderPrefs,
} from "./stagedReminders.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";

const MAX_CHECK_DELAY_MS = 60_000;

export function useTodoAlertNow(
  todos: readonly Pick<TodoItem, "title" | "completed">[],
  currentDate: string,
  prefs: StagedReminderPrefs & { dayStartHour?: number },
  granularity: "boundary" | "minute",
): { nowMs: number; includeTimed: boolean } {
  const [tick, setTick] = useState(() => Date.now());
  const dayStartHour = prefs.dayStartHour ?? 0;
  const includeTimed = currentDate === getLogicalTodoDate(new Date(), dayStartHour);

  const timedSignature = useMemo(() => {
    if (!includeTimed || !prefs.timedReminderEnabled) return "";
    if (
      prefs.approachingAlertLevel === "off" &&
      prefs.dueAlertLevel === "off" &&
      prefs.overdueAlertLevel === "off"
    ) {
      return "";
    }
    const keys: string[] = [];
    for (const todo of todos) {
      if (todo.completed) continue;
      const parsed = parseLeadingTodoTime(todo.title);
      if (parsed) keys.push(parsed.timeKey);
    }
    keys.sort();
    return keys.join(",");
  }, [
    includeTimed,
    prefs.approachingAlertLevel,
    prefs.dueAlertLevel,
    prefs.overdueAlertLevel,
    prefs.timedReminderEnabled,
    todos,
  ]);

  const latestRef = useRef({ todos, currentDate, prefs, granularity });
  latestRef.current = { todos, currentDate, prefs, granularity };

  useEffect(() => {
    let timerId: number | null = null;
    let wakeAt = 0;
    const arm = (current: number) => {
      if (timerId !== null) window.clearTimeout(timerId);
      const delayMs = Math.max(50, Math.min(MAX_CHECK_DELAY_MS, wakeAt - current + 50));
      timerId = window.setTimeout(() => {
        timerId = null;
        check();
      }, delayMs);
    };
    const check = () => {
      const current = Date.now();
      if (current >= wakeAt) schedule();
      else arm(current);
    };
    const schedule = () => {
      const current = Date.now();
      setTick(current);
      const latest = latestRef.current;
      const hour = latest.prefs.dayStartHour ?? 0;
      const dayBoundary = nextLogicalDayBoundaryMs(current, hour);
      const liveIncludeTimed = latest.currentDate === getLogicalTodoDate(new Date(current), hour);
      wakeAt = dayBoundary;
      if (liveIncludeTimed && timedSignature !== "") {
        if (latest.granularity === "minute") {
          const nextMinute = current - (current % 60_000) + 60_000;
          wakeAt = Math.min(nextMinute, dayBoundary);
        } else {
          const nextBoundary = nextTodoAlertBoundaryMs(
            latest.todos,
            latest.currentDate,
            current,
            latest.prefs,
          );
          if (nextBoundary !== null) {
            wakeAt = Math.min(nextBoundary, dayBoundary);
          }
        }
      }
      arm(current);
    };
    const onWake = () => {
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      check();
    };
    schedule();
    window.addEventListener?.("focus", onWake);
    if (typeof document !== "undefined") document.addEventListener?.("visibilitychange", onWake);
    return () => {
      if (timerId !== null) window.clearTimeout(timerId);
      window.removeEventListener?.("focus", onWake);
      if (typeof document !== "undefined") document.removeEventListener?.("visibilitychange", onWake);
    };
  }, [
    currentDate,
    dayStartHour,
    granularity,
    includeTimed,
    prefs.approachingAlertLevel,
    prefs.dueAlertLevel,
    prefs.overdueAlertLevel,
    prefs.timedApproachingMinutes,
    prefs.timedOverdueMinutes,
    prefs.timedReminderEnabled,
    timedSignature,
  ]);

  return { nowMs: tick, includeTimed };
}
