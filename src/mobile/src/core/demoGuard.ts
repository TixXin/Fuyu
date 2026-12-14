const listeners = new Set<(active: boolean) => void>();
let demoActive = false;

export function isDemoMode(): boolean {
  return demoActive;
}

export function setDemoMode(active: boolean): void {
  if (active === demoActive) return;
  demoActive = active;
  for (const listener of listeners) listener(active);
}

export function onDemoModeChange(listener: (active: boolean) => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
