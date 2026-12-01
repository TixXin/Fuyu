import type { MarketCatalogAction } from "@fuyu/plugin-services";

export type ActionMarketLocale = "zh-CN" | "en";
export type ActionMarketStatus = "revoked" | "blocked" | "update" | "installed" | "off" | "other" | "install" | "none";
export type ActionMarketSort = "recommended" | "newest" | "recent";

export const ACTIONS_CATEGORY = "@actions";

export function localizedText(value: unknown, locale: ActionMarketLocale, fallback = ""): string {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object") return fallback;
  const table = value as Record<string, unknown>;
  const picked = table[locale] ?? table["zh-CN"] ?? table.en;
  return typeof picked === "string" && picked ? picked : fallback;
}

export function actionStatus(action: MarketCatalogAction): ActionMarketStatus {
  if (action.revoked?.level === "disable" && action.installed) return "revoked";
  if (action.installed === "market") {
    if (action.candidate) return "update";
    return action.enabled ? "installed" : "off";
  }
  if (action.blocked && !action.candidate) return "blocked";
  if (action.installed === "other") return "other";
  return action.candidate ? "install" : "none";
}

const haystack = (action: MarketCatalogAction) =>
  [action.id, action.publisher.github, ...action.keywords, ...Object.values(action.title ?? {}), ...Object.values(action.description ?? {})]
    .filter((part): part is string => typeof part === "string")
    .join("\n")
    .toLowerCase();

export function filterActions(actions: readonly MarketCatalogAction[], query: string): MarketCatalogAction[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...actions];
  return actions.filter((action) => {
    const text = haystack(action);
    return words.every((word) => text.includes(word));
  });
}

const timeOf = (value: string | null | undefined) => {
  const parsed = value ? Date.parse(value) : Number.NaN;
  return Number.isFinite(parsed) ? parsed : 0;
};

export function sortActions(actions: readonly MarketCatalogAction[], sort: ActionMarketSort, locale: ActionMarketLocale): MarketCatalogAction[] {
  const byTitle = (a: MarketCatalogAction, b: MarketCatalogAction) => localizedText(a.title, locale, a.id).localeCompare(localizedText(b.title, locale, b.id), locale);
  const sorted = [...actions];
  if (sort === "newest") return sorted.sort((a, b) => timeOf(b.firstPublishedAt) - timeOf(a.firstPublishedAt) || byTitle(a, b));
  if (sort === "recent") return sorted.sort((a, b) => timeOf(b.candidate?.publishedAt) - timeOf(a.candidate?.publishedAt) || byTitle(a, b));
  return sorted.sort((a, b) => Number(b.official) - Number(a.official) || byTitle(a, b));
}

export function revocationReason(action: MarketCatalogAction, locale: ActionMarketLocale): string {
  return (action.revoked?.reasons ?? []).map((reason) => localizedText(reason, locale)).filter(Boolean).join("; ");
}
