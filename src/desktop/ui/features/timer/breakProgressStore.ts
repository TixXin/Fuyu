import { useEffect, useSyncExternalStore } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval.ts";
import { getBreakProgress, resetBreakProgress as reset } from "./api.ts";
import type { BreakProgress } from "./breakReminders.ts";

const REFRESH_MS = 15_000;

let current: BreakProgress = {};
const listeners = new Set<() => void>();

const logFailure = (error: unknown) => console.error("Failed to read the break reminders", error);

function show(next: BreakProgress) {
  current = next;
  for (const listener of listeners) listener();
}

function load() {
  return getBreakProgress().then((progress) => show(progress ?? {}));
}

export function resetBreakProgress(id: string) {
  show({ ...current, [id]: 0 });
  void reset(id).then(load).catch(logFailure);
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useBreakProgress(active: boolean): BreakProgress {
  useEffect(() => {
    if (!active) return;
    const refresh = () => void load().catch(logFailure);
    refresh();
    return visibilityInterval(refresh, REFRESH_MS);
  }, [active]);
  return useSyncExternalStore(subscribe, () => current);
}
