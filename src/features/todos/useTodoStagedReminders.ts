import { useEffect, useRef } from "react";
import { windowServices } from "../plugin-kernel/services.ts";
import { getForegroundApp, getForegroundFullscreen, notifyTodo } from "./api.ts";
import { NO_GAME_QUIET, notifyUnlessGameQuiet, type ForegroundReads, type TodoGameQuietSettings } from "./gameQuiet.ts";
import { dispatchStagedTodoReminders, type StagedReminderPrefs, type StagedReminderText } from "./stagedReminders.ts";
import type { TodoItem } from "./types.ts";

const POLL_INTERVAL_MS = 15_000;
const remindedStagedTimed = new Set<string>();
const remindedStagedDeadlines = new Set<string>();
const FOREGROUND: ForegroundReads = { fullscreen: getForegroundFullscreen, app: getForegroundApp };

export function useTodoStagedReminders({
  enabled = true,
  prefs,
  date,
  todos,
  text,
  gameQuiet = NO_GAME_QUIET,
  onCompleteTodo,
}: {
  enabled?: boolean;
  prefs: StagedReminderPrefs;
  date: string;
  todos: readonly TodoItem[];
  text: StagedReminderText;
  gameQuiet?: TodoGameQuietSettings;
  onCompleteTodo?: (todoId: string) => void;
}) {
  const bootedAtRef = useRef<number | null>(null);
  if (bootedAtRef.current === null) {
    bootedAtRef.current = Date.now();
  }
  const onCompleteRef = useRef(onCompleteTodo);
  onCompleteRef.current = onCompleteTodo;
  const textRef = useRef(text);
  textRef.current = text;
  const gameQuietRef = useRef(gameQuiet);
  gameQuietRef.current = gameQuiet;
  const hasComplete = Boolean(onCompleteTodo);

  const hasPopupStage =
    prefs.approachingAlertLevel === "strong" ||
    prefs.dueAlertLevel === "strong" ||
    prefs.overdueAlertLevel === "strong";
  const active = enabled && hasPopupStage && (prefs.timedReminderEnabled || prefs.deadlineReminderEnabled);

  useEffect(() => {
    if (!active) return;
    const bootedAtMs = bootedAtRef.current ?? Date.now();
    const complete = hasComplete ? (todoId: string) => onCompleteRef.current?.(todoId) : undefined;
    const check = () => {
      dispatchStagedTodoReminders({
        services: windowServices,
        date,
        todos,
        nowMs: Date.now(),
        bootedAtMs,
        prefs,
        timedSeen: remindedStagedTimed,
        deadlineSeen: remindedStagedDeadlines,
        text: textRef.current,
        onCompleteTodo: complete,
        notifyDesktop: (tag, title, body) => {
          void notifyUnlessGameQuiet(gameQuietRef.current, FOREGROUND, () => notifyTodo(tag, title, body)).catch(
            () => undefined,
          );
        },
      });
    };
    check();
    const unwatch = windowServices.watch(check);
    const interval = prefs.timedReminderEnabled ? window.setInterval(check, POLL_INTERVAL_MS) : null;
    window.addEventListener("focus", check);
    return () => {
      unwatch();
      if (interval !== null) window.clearInterval(interval);
      window.removeEventListener("focus", check);
    };
  }, [active, date, hasComplete, prefs, todos]);
}
