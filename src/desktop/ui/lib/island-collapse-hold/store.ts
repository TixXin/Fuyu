const holds = new Map<string, string | null>();
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

export function setCollapseHold(id: string, page: string | null, active: boolean) {
  const prev = holds.has(id) ? holds.get(id) : undefined;
  if (!active) {
    if (prev === undefined) return;
    holds.delete(id);
    emit();
    return;
  }
  if (prev === page) return;
  holds.set(id, page);
  emit();
}

export function hasCollapseHoldForPage(page: string): boolean {
  for (const target of holds.values()) {
    if (target === null || target === page) return true;
  }
  return false;
}

export function subscribeCollapseHold(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function resetCollapseHolds() {
  if (holds.size === 0) return;
  holds.clear();
  emit();
}
