import { useIsFocused } from "expo-router";
import { useLayoutEffect, useRef } from "react";
import { announceShift } from "./shiftClock.ts";
import { shiftTrigger, type ShiftSnapshot } from "./orderShift.ts";

export function useShiftWatch(keys: readonly string[], extra = ""): void {
  const last = useRef<ShiftSnapshot | null>(null);
  const focused = useIsFocused();
  const signature = keys.join("\u0001");
  const latest = useRef(keys);
  latest.current = keys;
  useLayoutEffect(() => {
    const next = { keys: latest.current, extra };
    if (focused && shiftTrigger(last.current, next)) announceShift();
    last.current = next;
  }, [signature, extra, focused]);
}

export function ShiftWatch({ keys, extra }: { keys: readonly string[]; extra?: string }) {
  useShiftWatch(keys, extra);
  return null;
}
