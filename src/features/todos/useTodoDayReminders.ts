import { useEffect, useRef, useState } from "react";
import { useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services.ts";
import { getForegroundFullscreen, listenForegroundFullscreen, notifyTodo } from "./api.ts";
import { hasActiveTodoReminders, hasStagedPopupStage, runTodoReminderCycle } from "./reminderScheduler.ts";
import { sharedTodoReminderSeen } from "./reminderSeenStore.ts";
import type { TodoPrefs } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";

const MAX_TIMEOUT_MS = 60_000;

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

export function useTodoDayReminders(
  prefs: TodoPrefs,
  date: string,
  todos: readonly TodoItem[],
  onCompleteTodo?: (todoId: string) => void,
  gameDoNotDisturb = false,
) {
  const text = useTranslation().todoIsland.reminders;
  const bootedAtRef = useRef<number | null>(null);
  if (bootedAtRef.current === null) {
    bootedAtRef.current = Date.now();
  }
  const wrapUpArmedAtRef = useRef<number>(Date.now());
  const prevWrapUpConfigRef = useRef<string>("");
  const wrapUpKey = `${prefs.wrapUpReminderEnabled ? "1" : "0"}:${prefs.wrapUpReminderTime}:${date}`;
  if (prevWrapUpConfigRef.current !== wrapUpKey) {
    prevWrapUpConfigRef.current = wrapUpKey;
    wrapUpArmedAtRef.current = Date.now();
  }

  const onCompleteRef = useRef(onCompleteTodo);
  onCompleteRef.current = onCompleteTodo;
  const textRef = useRef(text);
  textRef.current = text;
  const hasComplete = Boolean(onCompleteTodo);

  const active = hasActiveTodoReminders(prefs);
  const doNotDisturb = useFullscreenQuiet(hasStagedPopupStage(prefs) && gameDoNotDisturb);
  const dndRef = useRef(doNotDisturb);
  dndRef.current = doNotDisturb;

  useEffect(() => {
    if (!active) return;
    let timerId: number | null = null;
    const bootedAtMs = bootedAtRef.current ?? Date.now();
    const complete = hasComplete ? (todoId: string) => onCompleteRef.current?.(todoId) : undefined;

    const scheduleNext = () => {
      if (timerId !== null) {
        window.clearTimeout(timerId);
        timerId = null;
      }
      const nowMs = Date.now();
      const { nextWakeMs } = runTodoReminderCycle({
        services: windowServices,
        currentTodoDate: date,
        todos,
        nowMs,
        bootedAtMs,
        wrapUpArmedAtMs: wrapUpArmedAtRef.current,
        prefs,
        seenStore: sharedTodoReminderSeen,
        text: textRef.current,
        wrapUpTitle: (openCount) => textRef.current.wrapUp(openCount),
        onCompleteTodo: complete,
        doNotDisturb: dndRef.current,
        notifyDesktop: (tag, title, body) => {
          void notifyTodo(tag, title, body).catch(() => undefined);
        },
      });
      const delayMs = Math.max(250, Math.min(MAX_TIMEOUT_MS, nextWakeMs - nowMs + 50));
      timerId = window.setTimeout(scheduleNext, delayMs);
    };

    const onVisible = () => {
      if (!document.hidden) scheduleNext();
    };

    scheduleNext();
    const unwatch = windowServices.watch(scheduleNext);
    window.addEventListener("focus", scheduleNext);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      unwatch();
      if (timerId !== null) window.clearTimeout(timerId);
      window.removeEventListener("focus", scheduleNext);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [active, date, hasComplete, prefs, todos]);
}
