const listeners = new Set<() => void>();

export function notifyIslandIdleTucked(): void {
  for (const listener of [...listeners]) listener();
}

export function subscribeIslandIdleTucked(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
