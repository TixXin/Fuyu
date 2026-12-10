import { useSyncExternalStore } from "react";
import { readJsonNow, writeJson } from "./storage.ts";

export function storedChoice<T extends string>(key: string, read: (value: unknown) => T) {
  const listeners = new Set<() => void>();
  let value: T | null = null;
  const get = (): T => {
    if (value === null) value = read(readJsonNow<unknown>(key));
    return value;
  };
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
      if (next === get()) return;
      value = next;
      for (const listener of listeners) listener();
      await writeJson(key, next);
    },
    useValue: () => useSyncExternalStore(subscribe, get, get),
  };
}
