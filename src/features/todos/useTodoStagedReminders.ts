import { useEffect, useRef, useState } from "react";
import { windowServices } from "../plugin-kernel/services.ts";
import { getForegroundFullscreen, listenForegroundFullscreen, notifyTodo } from "./api.ts";
import { dispatchStagedTodoReminders, type StagedReminderPrefs, type StagedReminderText } from "./stagedReminders.ts";
import type { TodoItem } from "./types.ts";

const POLL_INTERVAL_MS = 15_000;
const remindedStagedTimed = new Set<string>();
const remindedStagedDeadlines = new Set<string>();

function useFullscreenQuiet(watching: boolean): boolean {
  const [fullscreen, setFullscreen] = useState(false);
  useEffect(() => {
    if (!watching) {
      setFullscreen(false);
      return;
    }
    let active = true;
    void getForegroundFullscreen()
      .then((view) => {
        if (active) setFullscreen(view.active);
      })
      .catch(() => undefined);
    const stop = listenForegroundFullscreen((view) => {
      if (active) setFullscreen(view.active);
    });
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [watching]);
  return watching && fullscreen;
}

export function useTodoStagedReminders({
  prefs,
  date,
  todos,
  text,
  gameDoNotDisturb = false,
  onCompleteTodo,
}: {
  prefs: StagedReminderPrefs;
  date: string;
  todos: readonly TodoItem[];
  text: StagedReminderText;
  gameDoNotDisturb?: boolean;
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
  const hasComplete = Boolean(onCompleteTodo);

  const hasPopupStage =
    prefs.approachingAlertLevel === "strong" ||
    prefs.dueAlertLevel === "strong" ||
    prefs.overdueAlertLevel === "strong" ||
    (prefs.deadlineReminderEnabled &&
      prefs.approachingAlertLevel !== "off" &&
      prefs.deadlineReminder !== "sameDay" &&
      Boolean(prefs.deadlineApproachingBanner));
  const active = hasPopupStage && (prefs.timedReminderEnabled || prefs.deadlineReminderEnabled);
  const doNotDisturb = useFullscreenQuiet(active && gameDoNotDisturb);
  const dndRef = useRef(doNotDisturb);
  dndRef.current = doNotDisturb;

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
        doNotDisturb: dndRef.current,
        notifyDesktop: (tag, title, body) => {
          void notifyTodo(tag, title, body).catch(() => undefined);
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
