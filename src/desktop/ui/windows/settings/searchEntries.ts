import type { SettingsSearchEntry } from "./settingsSearch";

let cached: SettingsSearchEntry[] | null = null;
let loading: Promise<SettingsSearchEntry[]> | null = null;

export function loadSearchEntries(): Promise<SettingsSearchEntry[]> {
  if (cached) return Promise.resolve(cached);
  loading ??= import("./searchIndex.json").then((module) => (cached = module.default.entries as SettingsSearchEntry[]));
  return loading;
}

export function getCachedSearchEntries(): SettingsSearchEntry[] | null {
  return cached;
}

export function isSearchIndexLoaded(): boolean {
  return cached !== null;
}
