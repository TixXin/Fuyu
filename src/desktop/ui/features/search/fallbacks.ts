import type { SearchEntry } from "./match.ts";
import { MARKET_SOURCE } from "./marketTarget.ts";

export type BuiltinFallbackId = "web" | "ask" | "market";

export type FallbackItem =
  | { kind: "builtin"; id: BuiltinFallbackId }
  | { kind: "entry"; source: string; id: string; title: string; subtitle?: string; icon?: string }
  | { kind: "url"; id: string; title: string; urlTemplate: string; icon?: string }
  | { kind: "command"; plugin: string; command: string; title: string; pluginName: string; view: boolean };

export type FallbackLabels = {
  webTitle: (query: string) => string;
  webSubtitle: string;
  askTitle: (query: string) => string;
  askSubtitle: string;
  marketTitle: (query: string) => string;
  marketSubtitle: string;
  customSubtitle: (query: string) => string;
  commandSubtitle: (plugin: string, query: string) => string;
  badge: string;
};

export type FallbackRow = {
  key: string;
  item: FallbackItem;
  title: string;
  subtitle: string;
  icon: string;
  badge: string;
};

export const FALLBACKS_VERSION = 1;
export const MAX_FALLBACKS = 20;

const BUILTIN_IDS = new Set<BuiltinFallbackId>(["web", "ask", "market"]);
const DEFAULT_WEB_TEMPLATE = "https://www.bing.com/search?q={{query}}";

export const DEFAULT_FALLBACKS: readonly FallbackItem[] = [
  { kind: "builtin", id: "web" },
  { kind: "builtin", id: "ask" },
  { kind: "builtin", id: "market" },
];

export function fallbackKey(item: FallbackItem): string {
  if (item.kind === "builtin") return `builtin:${item.id}`;
  if (item.kind === "url") return `url:${item.id}`;
  if (item.kind === "command") return `command:${item.plugin}\u0000${item.command}`;
  return entryFallbackKey(item.source, item.id);
}

export function entryFallbackKey(source: string, id: string): string {
  return `entry:${source}\u0000${id}`;
}

export function isValidUrlTemplate(template: string): boolean {
  const trimmed = template.trim();
  if (!trimmed || trimmed.length > 500) return false;
  const sample = trimmed.split("{{query}}").join("test").split("{query}").join("test");
  try {
    const parsed = new URL(sample);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function buildWebSearchUrl(query: string, template = DEFAULT_WEB_TEMPLATE): string {
  const safeTemplate = isValidUrlTemplate(template) ? template.trim() : DEFAULT_WEB_TEMPLATE;
  const encoded = encodeURIComponent(query.trim());
  if (safeTemplate.includes("{{query}}")) return safeTemplate.split("{{query}}").join(encoded);
  if (safeTemplate.includes("{query}")) return safeTemplate.split("{query}").join(encoded);
  const sep = safeTemplate.includes("?") ? "&" : "?";
  return `${safeTemplate}${sep}q=${encoded}`;
}

export function canPinAsFallback(entry: Pick<SearchEntry, "source" | "id">): boolean {
  if (!entry.source || !entry.id) return false;
  return entry.source !== MARKET_SOURCE;
}

export function normalizeSearchFallbacks(raw: unknown): FallbackItem[] {
  if (!raw || typeof raw !== "object" || (raw as { version?: unknown }).version !== FALLBACKS_VERSION) {
    return [...DEFAULT_FALLBACKS];
  }
  const items = (raw as { items?: unknown }).items;
  if (!Array.isArray(items)) return [...DEFAULT_FALLBACKS];
  const seen = new Set<string>();
  const clean: FallbackItem[] = [];
  for (const entry of items) {
    if (clean.length >= MAX_FALLBACKS || !entry || typeof entry !== "object") continue;
    const candidate = entry as Record<string, unknown>;
    let normalized: FallbackItem | null = null;
    if (candidate.kind === "builtin" && typeof candidate.id === "string" && BUILTIN_IDS.has(candidate.id as BuiltinFallbackId)) {
      normalized = { kind: "builtin", id: candidate.id as BuiltinFallbackId };
    } else if (candidate.kind === "entry") {
      const source = typeof candidate.source === "string" ? candidate.source.trim().slice(0, 120) : "";
      const id = typeof candidate.id === "string" ? candidate.id.trim().slice(0, 200) : "";
      const title = typeof candidate.title === "string" ? candidate.title.trim().slice(0, 200) : "";
      if (source && id && title && canPinAsFallback({ source, id })) {
        const subtitle = typeof candidate.subtitle === "string" ? candidate.subtitle.trim().slice(0, 300) : "";
        const icon = typeof candidate.icon === "string" ? candidate.icon.trim().slice(0, 64) : "";
        normalized = {
          kind: "entry",
          source,
          id,
          title,
          ...(subtitle ? { subtitle } : {}),
          ...(icon ? { icon } : {}),
        };
      }
    } else if (candidate.kind === "url") {
      const id = typeof candidate.id === "string" ? candidate.id.trim().slice(0, 120) : "";
      const title = typeof candidate.title === "string" ? candidate.title.trim().slice(0, 120) : "";
      const urlTemplate = typeof candidate.urlTemplate === "string" ? candidate.urlTemplate.trim() : "";
      if (id && title && isValidUrlTemplate(urlTemplate)) {
        const icon = typeof candidate.icon === "string" ? candidate.icon.trim().slice(0, 64) : "";
        normalized = { kind: "url", id, title, urlTemplate, ...(icon ? { icon } : {}) };
      }
    }
    if (!normalized) continue;
    const key = fallbackKey(normalized);
    if (seen.has(key)) continue;
    seen.add(key);
    clean.push(normalized);
  }
  return clean;
}

export function toggleEntryFallback(
  items: readonly FallbackItem[],
  entry: Pick<SearchEntry, "source" | "id" | "title" | "subtitle" | "icon">,
): { items: FallbackItem[]; added: boolean } {
  if (!canPinAsFallback(entry)) return { items: [...items], added: false };
  const key = entryFallbackKey(entry.source, entry.id);
  const exists = items.some((item) => fallbackKey(item) === key);
  if (exists) {
    return { items: items.filter((item) => fallbackKey(item) !== key), added: false };
  }
  const addedItem: FallbackItem = {
    kind: "entry",
    source: entry.source,
    id: entry.id,
    title: entry.title,
    ...(entry.subtitle ? { subtitle: entry.subtitle } : {}),
    ...(entry.icon ? { icon: entry.icon } : {}),
  };
  return { items: [...items, addedItem].slice(0, MAX_FALLBACKS), added: true };
}

export function removeFallback(items: readonly FallbackItem[], key: string): FallbackItem[] {
  return items.filter((item) => fallbackKey(item) !== key);
}

export function buildFallbackRows(query: string, items: readonly FallbackItem[], labels: FallbackLabels): FallbackRow[] {
  const trimmed = query.trim();
  if (!trimmed) return [];
  return items.map((item) => {
    const key = fallbackKey(item);
    if (item.kind === "builtin") {
      if (item.id === "web") {
        return { key, item, title: labels.webTitle(trimmed), subtitle: labels.webSubtitle, icon: "globe", badge: labels.badge };
      }
      if (item.id === "ask") {
        return { key, item, title: labels.askTitle(trimmed), subtitle: labels.askSubtitle, icon: "wand", badge: labels.badge };
      }
      return { key, item, title: labels.marketTitle(trimmed), subtitle: labels.marketSubtitle, icon: "store", badge: labels.badge };
    }
    if (item.kind === "url") {
      return { key, item, title: item.title, subtitle: labels.customSubtitle(trimmed), icon: item.icon ?? "globe", badge: labels.badge };
    }
    if (item.kind === "command") {
      return { key, item, title: item.title, subtitle: labels.commandSubtitle(item.pluginName, trimmed), icon: "zap", badge: labels.badge };
    }
    return {
      key,
      item,
      title: item.title,
      subtitle: item.subtitle ?? labels.customSubtitle(trimmed),
      icon: item.icon ?? "zap",
      badge: labels.badge,
    };
  });
}
