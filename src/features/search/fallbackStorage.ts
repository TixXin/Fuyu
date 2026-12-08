import { readJson, writeJson } from "../../lib/storage.ts";
import { FALLBACKS_VERSION, normalizeSearchFallbacks, type FallbackItem } from "./fallbacks.ts";

export const SEARCH_FALLBACKS_KEY = "fuyu-search-fallbacks";

export function loadSearchFallbacks(): FallbackItem[] {
  return normalizeSearchFallbacks(readJson(SEARCH_FALLBACKS_KEY));
}

export function saveSearchFallbacks(items: readonly FallbackItem[]): void {
  writeJson(SEARCH_FALLBACKS_KEY, { version: FALLBACKS_VERSION, items });
}
