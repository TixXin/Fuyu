import { act } from "react";

export function holdLongTimers(minDelayMs = 1000) {
  const realSet = window.setTimeout;
  const realClear = window.clearTimeout;
  const held = new Map<number, () => void>();
  let nextId = -1;
  window.setTimeout = ((handler: TimerHandler, timeout?: number, ...args: unknown[]) => {
    if (typeof handler !== "function" || (timeout ?? 0) < minDelayMs) return realSet(handler, timeout, ...args);
    const id = nextId--;
    held.set(id, () => handler(...args));
    return id;
  }) as typeof window.setTimeout;
  window.clearTimeout = ((id?: number) => {
    if (id !== undefined && held.delete(id)) return;
    realClear(id);
  }) as typeof window.clearTimeout;
  return {
    pending: () => held.size,
    fire: () => act(async () => {
      const due = [...held.values()];
      held.clear();
      due.forEach((run) => run());
    }),
    restore: () => {
      window.setTimeout = realSet;
      window.clearTimeout = realClear;
    },
  };
}
