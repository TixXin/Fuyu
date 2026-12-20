const listeners = new Set<() => void>();

export function notifyIslandManualTuck(): void {
  for (const listener of [...listeners]) listener();
}

export function subscribeIslandManualTuck(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
