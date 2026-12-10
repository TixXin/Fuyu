import { matchesEntry, type InstalledEntry } from "./pluginEntries.ts";

export interface PluginHubGroups {
  withSettings: InstalledEntry[];
  without: InstalledEntry[];
}

export function pluginHubGroups(entries: readonly InstalledEntry[], query: string): PluginHubGroups {
  const shown = entries.filter((entry) => matchesEntry(entry, "all", query));
  return {
    withSettings: shown.filter((entry) => entry.settings !== false),
    without: shown.filter((entry) => entry.settings === false),
  };
}

export function pluginHubSelection(entries: readonly InstalledEntry[], picked: string | null): string | null {
  if (picked && entries.some((entry) => entry.id === picked)) return picked;
  const first = entries.find((entry) => entry.setup) ?? entries.find((entry) => entry.settings !== false) ?? entries[0];
  return first?.id ?? null;
}
