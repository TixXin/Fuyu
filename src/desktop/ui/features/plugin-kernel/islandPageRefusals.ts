import { useCallback, useEffect, useSyncExternalStore } from "react";
import { listenIslandPageRefusals } from "./api";

const SHOWN_MS = 10_000;

const refused = new Map<string, number>();
const watchers = new Set<() => void>();
let stopListening: Promise<() => void> | null = null;

function changed() {
  for (const watcher of watchers) watcher();
}

export function forgetIslandPageRefusal(pluginId: string) {
  window.clearTimeout(refused.get(pluginId));
  if (refused.delete(pluginId)) changed();
}

export function noteIslandPageRefusal(pluginId: string) {
  window.clearTimeout(refused.get(pluginId));
  refused.set(pluginId, window.setTimeout(() => forgetIslandPageRefusal(pluginId), SHOWN_MS));
  changed();
}

function follow() {
  stopListening ??= listenIslandPageRefusals(noteIslandPageRefusal);
  stopListening.catch((error: unknown) => console.error("Failed to listen for island pages that did not open", error));
}

export function useIslandPageRefused(pluginId: string): boolean {
  useEffect(follow, []);
  const subscribe = useCallback((watcher: () => void) => {
    watchers.add(watcher);
    return () => void watchers.delete(watcher);
  }, []);
  return useSyncExternalStore(subscribe, () => refused.has(pluginId));
}
