import generated from "./plugins.generated.json";

export type PluginCategory = "efficiency" | "tools" | "dev" | "info" | "todo" | "media";
export type PluginTier = "official" | "recommended" | "verified" | "community";

export interface MarketPlugin {
  name: string;
  id: string;
  scope: string;
  nameZh: string;
  nameEn: string;
  descZh: string;
  descEn: string;
  author: string;
  authorUrl: string;
  official: boolean;
  verified: boolean;
  tier: PluginTier;
  installs: number;
  version: string;
  publishedAt: string | null;
  network: boolean;
  category: PluginCategory;
  keywords: string[];
  platforms: string[];
  repository: string | null;
  funding: string | null;
  icon: string | null;
  installLink: string;
  likes: number | null;
}

export interface AuthorEntry {
  author: string;
  count: number;
  installs: number;
}

export const MARKET_PLUGINS = generated.plugins as unknown as MarketPlugin[];

export const MARKET_SNAPSHOT = {
  source: generated.source,
  serial: generated.serial,
  generatedAt: generated.generatedAt,
};

export function listAuthors(plugins: MarketPlugin[]): AuthorEntry[] {
  const byAuthor = new Map<string, AuthorEntry>();
  for (const p of plugins) {
    const entry = byAuthor.get(p.author) ?? { author: p.author, count: 0, installs: 0 };
    entry.count += 1;
    entry.installs += p.installs;
    byAuthor.set(p.author, entry);
  }
  return [...byAuthor.values()].sort((a, b) => b.count - a.count || b.installs - a.installs || a.author.localeCompare(b.author));
}

export function totalInstalls(plugins: MarketPlugin[]): number {
  return plugins.reduce((sum, p) => sum + p.installs, 0);
}

export function formatCount(value: number, lang: "zh" | "en"): string {
  return new Intl.NumberFormat(lang === "zh" ? "zh-CN" : "en-US", { notation: value >= 10000 ? "compact" : "standard" }).format(value);
}
