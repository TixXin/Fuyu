import { useCallback, useSyncExternalStore } from "react";
import type { PluginSurfacePref, PluginSurfacePrefsState } from "./prefs.ts";
import {
  PLUGIN_SURFACE_PREFS_KEY,
  loadPluginSurfacePrefs,
  saveGlobalSurfaceReveal,
  savePluginSurfacePref,
} from "./storage.ts";

let cached: PluginSurfacePrefsState | null = null;
const listeners = new Set<() => void>();

function snapshot(): PluginSurfacePrefsState {
  cached ??= loadPluginSurfacePrefs();
  return cached;
}

function refresh() {
  cached = null;
  for (const listener of [...listeners]) listener();
}

function onStorage(event: StorageEvent) {
  if (event.key === null || event.key === PLUGIN_SURFACE_PREFS_KEY) refresh();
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

export function notifyPluginSurfacePrefsChanged() {
  refresh();
}

export function usePluginSurfacePrefs(): PluginSurfacePrefsState & {
  setPluginPref: (pluginId: string, patch: Partial<PluginSurfacePref>) => void;
  setAllowReveal: (allowReveal: boolean) => void;
} {
  const state = useSyncExternalStore(subscribe, snapshot, snapshot);
  const setPluginPref = useCallback((pluginId: string, patch: Partial<PluginSurfacePref>) => {
    savePluginSurfacePref(pluginId, patch);
    refresh();
  }, []);
  const setAllowReveal = useCallback((allowReveal: boolean) => {
    saveGlobalSurfaceReveal(allowReveal);
    refresh();
  }, []);
  return { ...state, setPluginPref, setAllowReveal };
}
