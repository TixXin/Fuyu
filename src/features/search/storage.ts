import { readJson, writeJson } from "../../lib/storage.ts";
import type { UsageMap } from "./match.ts";
import { normalizeSearchPins, type PinnedSearchItem } from "./pins.ts";

export const SEARCH_USAGE_KEY = "fuyu-search-usage";
export const SEARCH_PINS_KEY = "fuyu-search-pins";
const VERSION = 1;
const MAX_ITEMS = 300;

export function normalizeSearchUsage(raw: unknown): Record<string, { count: number; at: number }> {
  if (!raw || typeof raw !== "object" || (raw as { version?: unknown }).version !== VERSION) return {};
  const items = (raw as { items?: unknown }).items;
  if (!items || typeof items !== "object" || Array.isArray(items)) return {};
  const clean: Record<string, { count: number; at: number }> = {};
  for (const [key, value] of Object.entries(items as Record<string, unknown>).slice(0, MAX_ITEMS)) {
    if (!key.includes("\u0000") || !value || typeof value !== "object") continue;
    const { count, at } = value as { count?: unknown; at?: unknown };
    if (typeof count !== "number" || !Number.isInteger(count) || count < 1) continue;
    if (typeof at !== "number" || !Number.isFinite(at)) continue;
    clean[key] = { count: Math.min(count, 1_000_000), at };
  }
  return clean;
}

export function loadSearchUsage(): UsageMap {
  return normalizeSearchUsage(readJson(SEARCH_USAGE_KEY));
}

export function saveSearchUsage(items: UsageMap): void {
  writeJson(SEARCH_USAGE_KEY, { version: VERSION, items });
}

export function loadSearchPins(): PinnedSearchItem[] {
  return normalizeSearchPins(readJson(SEARCH_PINS_KEY));
}

export function saveSearchPins(items: readonly PinnedSearchItem[]): void {
  writeJson(SEARCH_PINS_KEY, { version: VERSION, items });
}
