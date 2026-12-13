import { useCallback, useEffect, useState } from "react";
import { reportNoticePause } from "./api.ts";
import { startPause, type NoticePause, type NoticePauseChoice } from "./noticePause.ts";
import { loadNoticePause, NOTICE_PAUSE_KEY, saveNoticePause } from "./storage.ts";

const followers = new Set<() => void>();

const same = (left: NoticePause | null, right: NoticePause | null) => left?.choice === right?.choice && left?.until === right?.until;

export function useNoticePause() {
  const [pause, setPause] = useState<NoticePause | null>(() => loadNoticePause());

  useEffect(() => {
    const reload = () => setPause((current) => {
      const next = loadNoticePause();
      return same(current, next) ? current : next;
    });
    const follow = (event: StorageEvent) => {
      if (event.key === NOTICE_PAUSE_KEY || event.key === null) reload();
    };
    followers.add(reload);
    window.addEventListener("storage", follow);
    return () => {
      followers.delete(reload);
      window.removeEventListener("storage", follow);
    };
  }, []);

  useEffect(() => reportNoticePause(pause), [pause]);

  const until = pause?.until ?? null;
  useEffect(() => {
    if (until === null) return;
    const timer = window.setTimeout(() => followers.forEach((reload) => reload()), Math.max(0, until - Date.now()) + 50);
    return () => window.clearTimeout(timer);
  }, [until]);

  const change = useCallback((choice: NoticePauseChoice | null) => {
    saveNoticePause(choice ? startPause(choice, Date.now()) : null);
    followers.forEach((reload) => reload());
  }, []);

  return { pause, paused: pause !== null, change };
}
