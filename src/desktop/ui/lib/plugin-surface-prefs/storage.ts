import { readJson, writeJson } from "../storage.ts";
import {
  normalizePluginSurfacePrefs,
  withGlobalSurfaceReveal,
  withPluginSurfacePref,
  withSeenSurfacePlugin,
  type PluginSurfacePref,
  type PluginSurfacePrefsState,
} from "./prefs.ts";

export const PLUGIN_SURFACE_PREFS_KEY = "fuyu-plugin-surface-prefs";

export function loadPluginSurfacePrefs(): PluginSurfacePrefsState {
  return normalizePluginSurfacePrefs(readJson(PLUGIN_SURFACE_PREFS_KEY));
}

export function savePluginSurfacePref(pluginId: string, patch: Partial<PluginSurfacePref>): PluginSurfacePrefsState {
  const next = withPluginSurfacePref(loadPluginSurfacePrefs(), pluginId, patch);
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return next;
}

export function saveGlobalSurfaceReveal(allowReveal: boolean): PluginSurfacePrefsState {
  const next = withGlobalSurfaceReveal(loadPluginSurfacePrefs(), allowReveal);
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return next;
}

export function rememberSurfacePlugin(pluginId: string): boolean {
  const next = withSeenSurfacePlugin(loadPluginSurfacePrefs(), pluginId);
  if (!next) return false;
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return true;
}
