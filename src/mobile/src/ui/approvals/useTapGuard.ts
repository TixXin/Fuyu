import { useIsFocused } from "expo-router";
import { useEffect, useLayoutEffect, useReducer, useRef, useSyncExternalStore, type ComponentRef } from "react";
import type { View } from "react-native";
import { canTap, followKey, placeMoved, tapWait, type TapGuard } from "./approvalGate.ts";
import { monoNow } from "./monoClock.ts";
import { announceShift, readShift, subscribeContent, subscribeShift } from "./shiftClock.ts";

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
  const viewRef = useRef<ComponentRef<typeof View>>(null);
  const isFocused = useIsFocused();
  const focused = useRef(isFocused);
  focused.current = isFocused;
  useLayoutEffect(() => {
    if (focused.current) announceShift();
    return () => {
      if (focused.current) announceShift();
    };
  }, []);
  const measure = useRef(() => {
    viewRef.current?.measureInWindow((_x, y) => {
      const moved = placeMoved(place.current, y);
      place.current = y;
      if (moved && focused.current) announceShift();
    });
  });
  useEffect(() => subscribeContent(() => requestAnimationFrame(measure.current)), []);
  const [, bump] = useReducer((count: number) => count + 1, 0);
  const now = monoNow();
  guard.current = followKey(guard.current, key, now);
  const since = guard.current.since;
  const wait = tapWait(guard.current, key, now, last, shifted);
  useEffect(() => {
    const left = tapWait({ key, since }, key, monoNow(), last, shifted);
    if (left <= 0) return;
    const timer = setTimeout(bump, left + 20);
    return () => clearTimeout(timer);
  }, [key, since, last, shifted]);
  const tap = (run: () => void) => {
    const at = monoNow();
    if (!guard.current || !canTap(guard.current, key, at, lastTap, busy, readShift())) return;
    lastTap = at;
    for (const listener of listeners) listener();
    run();
  };
  return { ready: !busy && wait === 0, tap, viewRef, onLayout: () => measure.current() };
}
