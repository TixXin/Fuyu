import { useCallback, useSyncExternalStore } from "react";
import {
  COLLAPSED_GESTURES_KEY,
  loadCollapsedGestures,
  updateCollapsedGesture,
} from "./storage.ts";
import type {
  CollapsedGestureBinding,
  CollapsedGestureBindings,
  CollapsedGestureSlot,
} from "./types.ts";

let cached: CollapsedGestureBindings | null = null;
const listeners = new Set<() => void>();

function snapshot(): CollapsedGestureBindings {
  cached ??= loadCollapsedGestures();
  return cached;
}

function refresh() {
  cached = null;
  for (const listener of [...listeners]) listener();
}

function onStorage(event: StorageEvent) {
  if (event.key === null || event.key === COLLAPSED_GESTURES_KEY) refresh();
}

function subscribe(listener: () => void) {
  if (listeners.size === 0 && typeof window !== "undefined") {
    cached = null;
    window.addEventListener("storage", onStorage);
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && typeof window !== "undefined") {
      window.removeEventListener("storage", onStorage);
    }
  };
}

export function useCollapsedGestures(): {
  bindings: CollapsedGestureBindings;
  setBinding: (slot: CollapsedGestureSlot, binding: CollapsedGestureBinding) => void;
} {
  const bindings = useSyncExternalStore(subscribe, snapshot, snapshot);
  const setBinding = useCallback((slot: CollapsedGestureSlot, binding: CollapsedGestureBinding) => {
    updateCollapsedGesture(slot, binding);
    refresh();
  }, []);
  return { bindings, setBinding };
}
