import { useEffect, useReducer, useRef, useSyncExternalStore } from "react";
import { canTap, followKey, tapWait, type TapGuard } from "./approvalGate.ts";

let lastTap = 0;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function readLastTap(): number {
  return lastTap;
}

export function useTapGuard(key: string, busy: boolean) {
  const last = useSyncExternalStore(subscribe, readLastTap);
  const guard = useRef<TapGuard | null>(null);
  const [, bump] = useReducer((count: number) => count + 1, 0);
  const now = Date.now();
  guard.current = followKey(guard.current, key, now);
  const since = guard.current.since;
  const wait = tapWait(guard.current, key, now, last);
  useEffect(() => {
    const left = tapWait({ key, since }, key, Date.now(), last);
    if (left <= 0) return;
    const timer = setTimeout(bump, left + 20);
    return () => clearTimeout(timer);
  }, [key, since, last]);
  const tap = (run: () => void) => {
    const at = Date.now();
    if (!guard.current || !canTap(guard.current, key, at, lastTap, busy)) return;
    lastTap = at;
    for (const listener of listeners) listener();
    run();
  };
  return { ready: !busy && wait === 0, tap };
}
