const listeners = new Set<() => void>();
const durationListeners = new Set<(ms: number | null) => void>();
let durationMs: number | null = null;

export function notifyIslandIdleTucked(): void {
  for (const listener of [...listeners]) listener();
}

export function subscribeIslandIdleTucked(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function setIslandIdleTuckMs(ms: number | null): void {
  if (durationMs === ms) return;
  durationMs = ms;
  for (const listener of [...durationListeners]) listener(ms);
}

export function subscribeIslandIdleTuckMs(listener: (ms: number | null) => void): () => void {
  durationListeners.add(listener);
  listener(durationMs);
  return () => durationListeners.delete(listener);
}
