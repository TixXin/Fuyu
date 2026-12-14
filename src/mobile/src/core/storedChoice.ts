import { useSyncExternalStore } from "react";
import { isDemoMode, onDemoModeChange } from "./demoGuard.ts";
import { readJsonNow, writeJson } from "./storage.ts";

export function storedChoice<T extends string>(key: string, read: (value: unknown) => T) {
  const listeners = new Set<() => void>();
  let value: T | null = null;
  let demoValue: T | null = null;
  const emit = () => {
    for (const listener of listeners) listener();
  };
  const readReal = (): T => {
    if (value === null) value = read(readJsonNow<unknown>(key));
    return value;
  };
  onDemoModeChange(() => {
    if (demoValue !== null) {
      demoValue = null;
      emit();
    }
  });
  const get = (): T => (isDemoMode() ? demoValue ?? readReal() : readReal());
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  };
  return {
    get,
    subscribe,
    async set(next: T) {
      if (isDemoMode()) {
        if (next === get()) return;
        demoValue = next;
        emit();
        return;
      }
      if (next === readReal()) return;
      value = next;
      emit();
      await writeJson(key, next);
    },
    useValue: () => useSyncExternalStore(subscribe, get, get),
  };
}
