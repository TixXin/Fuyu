import { readJson, writeJson } from "../../lib/storage.ts";

export const LEGACY_SWITCHES_KEY = "fuyu-legacy-switches";
export const BUILTIN_SWITCHES_CACHE_KEY = "fuyu-builtin-switches-cache";

export function loadMigratedSwitches(): Set<string> {
  const stored = readJson(LEGACY_SWITCHES_KEY);
  return new Set(Array.isArray(stored) ? stored.filter((field): field is string => typeof field === "string") : []);
}

export function saveMigratedSwitches(fields: Iterable<string>) {
  writeJson(LEGACY_SWITCHES_KEY, [...new Set(fields)].sort());
}

export function normalizeCachedBuiltinSwitches(value: unknown): Readonly<Record<string, boolean>> | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const result: Record<string, boolean> = {};
  let count = 0;
  for (const [key, enabled] of Object.entries(value as Record<string, unknown>)) {
    if (typeof enabled !== "boolean") continue;
    result[key] = enabled;
    count += 1;
  }
  return count > 0 ? result : null;
}

export function loadCachedBuiltinSwitches(): Readonly<Record<string, boolean>> | null {
  return normalizeCachedBuiltinSwitches(readJson(BUILTIN_SWITCHES_CACHE_KEY));
}

export function saveCachedBuiltinSwitches(plugins: readonly { id: string; enabled: boolean }[]): void {
  const sorted = [...plugins].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const next: Record<string, boolean> = {};
  for (const plugin of sorted) next[plugin.id] = plugin.enabled;
  const prev = loadCachedBuiltinSwitches();
  if (prev) {
    const prevKeys = Object.keys(prev);
    const nextKeys = Object.keys(next);
    if (prevKeys.length === nextKeys.length && nextKeys.every((key) => prev[key] === next[key])) return;
  }
  writeJson(BUILTIN_SWITCHES_CACHE_KEY, next);
}
