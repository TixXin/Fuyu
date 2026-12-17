import { useEffect, useLayoutEffect, useReducer, useRef, useSyncExternalStore } from "react";
import type { LayoutChangeEvent } from "react-native";
import { canTap, followKey, placeMoved, tapWait, type TapGuard } from "./approvalGate.ts";
import { announceShift, readShift, subscribeShift } from "./shiftClock.ts";

let lastTap = 0;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  const stop = subscribeShift(listener);
  return () => {
    listeners.delete(listener);
    stop();
  };
}

function readLastTap(): number {
  return lastTap;
}

export function useTapGuard(key: string, busy: boolean) {
  const last = useSyncExternalStore(subscribe, readLastTap);
  const shifted = useSyncExternalStore(subscribe, readShift);
  const guard = useRef<TapGuard | null>(null);
  const place = useRef<number | null>(null);
  useLayoutEffect(() => {
    announceShift();
    return announceShift;
  }, []);
  const [, bump] = useReducer((count: number) => count + 1, 0);
  const now = Date.now();
  guard.current = followKey(guard.current, key, now);
  const since = guard.current.since;
  const wait = tapWait(guard.current, key, now, last, shifted);
  useEffect(() => {
    const left = tapWait({ key, since }, key, Date.now(), last, shifted);
    if (left <= 0) return;
    const timer = setTimeout(bump, left + 20);
    return () => clearTimeout(timer);
  }, [key, since, last, shifted]);
  const tap = (run: () => void) => {
    const at = Date.now();
    if (!guard.current || !canTap(guard.current, key, at, lastTap, busy, readShift())) return;
    lastTap = at;
    for (const listener of listeners) listener();
    run();
  };
  const onLayout = (event: LayoutChangeEvent) => {
    const y = event.nativeEvent.layout.y;
    const moved = placeMoved(place.current, y);
    place.current = y;
    if (moved) announceShift();
  };
  return { ready: !busy && wait === 0, tap, onLayout };
}
