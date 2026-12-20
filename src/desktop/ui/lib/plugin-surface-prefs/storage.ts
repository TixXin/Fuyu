import { readJson, writeJson } from "../storage.ts";
import {
  normalizePluginSurfacePrefs,
  withGlobalSurfaceReveal,
  withPluginSurfaceDemotion,
  withPluginSurfacePref,
  withSeenSurfacePlugin,
  withSyncedSurfaceDemotions,
  type PluginSurfaceDemotion,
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

export function savePluginSurfaceDemotion(
  pluginId: string,
  demotion: PluginSurfaceDemotion | null,
): PluginSurfacePrefsState {
  const next = withPluginSurfaceDemotion(loadPluginSurfacePrefs(), pluginId, demotion);
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return next;
}

export function syncPluginSurfaceDemotions(
  incoming: Readonly<Record<string, PluginSurfaceDemotion>> | undefined | null,
  options: { authoritative?: boolean } = {},
): boolean {
  const next = withSyncedSurfaceDemotions(loadPluginSurfacePrefs(), incoming, options);
  if (!next) return false;
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return true;
}

export function rememberSurfacePlugin(pluginId: string): boolean {
  const next = withSeenSurfacePlugin(loadPluginSurfacePrefs(), pluginId);
  if (!next) return false;
  writeJson(PLUGIN_SURFACE_PREFS_KEY, next);
  return true;
}
