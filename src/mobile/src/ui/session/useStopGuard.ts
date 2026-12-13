import { useEffect, useReducer, useRef } from "react";
import type { PrimaryAction } from "./primaryAction.ts";
import { nextStopGuard, stopGuardRemaining } from "./sessionControl.ts";

export function useStopGuard(action: PrimaryAction, sessionKey: string): boolean {
  const prevSession = useRef(sessionKey);
  const prevAction = useRef<PrimaryAction | null>(null);
  const guardUntil = useRef(0);
  const [, bump] = useReducer((count: number) => count + 1, 0);

  if (prevSession.current !== sessionKey) {
    prevSession.current = sessionKey;
    prevAction.current = null;
    guardUntil.current = 0;
  }

  const now = Date.now();
  guardUntil.current = nextStopGuard(prevAction.current, action, guardUntil.current, now);
  prevAction.current = action;
  const remaining = stopGuardRemaining(guardUntil.current, now);

  useEffect(() => {
    const left = stopGuardRemaining(guardUntil.current, Date.now());
    if (left <= 0) return undefined;
    const timer = setTimeout(bump, left + 20);
    return () => clearTimeout(timer);
  }, [action, sessionKey, remaining]);

  return remaining > 0;
}
