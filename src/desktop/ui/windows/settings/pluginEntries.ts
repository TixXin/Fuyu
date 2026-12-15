import type { InstalledMarketPlugin, InstalledPluginReach, InstalledPluginSignature, MarketCatalogPlugin, MarketCatalogSnapshot, MarketLocalizedText, MarketRevocation } from "@fuyu/plugin-services";
import { isExternalPlugin } from "./pluginDisplay.ts";
import { iconSources, packageIconUrl } from "./pluginIconSources.ts";
import { newestMarketVersion, pluginPlaces, pluginSettingsKnown, type PluginPlace } from "./pluginReach.ts";
import { pluginRowStatus, type RowContext, type RowStatus } from "./pluginRowStatus.ts";
import { pluginSetupNeed, type PluginSetupNeed } from "./pluginSetupStore.ts";
import { stateOf } from "./pluginServiceStatus.ts";
import type { PluginStatus } from "./usePluginHostStatus";

export type PluginSourceKind = "official" | "market" | "manual" | "local";

export interface InstalledEntry {
  id: string;
  plugin: PluginStatus;
  market?: MarketCatalogPlugin;
  title: string;
  icons: string[];
  description: string | null;
  version: string | null;
  publisher: string | null;
  source: PluginSourceKind;
  managed: boolean;
  removable: boolean;
  enabled: boolean;
  revocation?: MarketRevocation | null;
  status: RowStatus;
  reach: InstalledPluginReach | null;
  marketVersion: string | null;
  settings: boolean | null;
  places: PluginPlace[];
  setup?: PluginSetupNeed | null;
  signature?: InstalledPluginSignature | null;
  unreviewed?: boolean;
  requires?: Record<string, string>;
  enhances?: Record<string, string>;
}

export type PluginTrust = "restricted" | "trusted";

export function pluginTrustOf(entry: Pick<InstalledEntry, "plugin" | "source" | "enabled" | "signature" | "unreviewed">): PluginTrust | null {
  if (entry.plugin.tier === "restricted") return "restricted";
  if (!entry.enabled) return null;
  if (entry.source === "manual") return entry.signature?.status === "verified-market" ? null : "trusted";
  return entry.unreviewed ? "trusted" : null;
}

export type InstalledFilter = "all" | "on" | "off" | "attention";

export function localized(value: Partial<MarketLocalizedText> | string | undefined | null, locale: string): string | null {
  if (!value) return null;
  if (typeof value === "string") return value.trim() || null;
  const text = locale === "en" ? value.en || value["zh-CN"] : value["zh-CN"] || value.en;
  return text?.trim() || null;
}

function titleOf(plugin: PluginStatus, market: MarketCatalogPlugin | undefined, installed: InstalledMarketPlugin | undefined, locale: string): string {
  const fromMarket = localized(market?.displayName, locale) ?? localized(installed?.displayName, locale);
  if (fromMarket) return fromMarket;
  const fromManifest = localized(plugin.displayName, locale);
  if (fromManifest) return fromManifest;
  const raw = plugin.name?.trim();
  if (!raw || raw.startsWith("./") || raw.startsWith("../") || raw.startsWith("file:")) return plugin.id;
  return raw;
}

function sourceOf(plugin: PluginStatus, market: MarketCatalogPlugin | undefined): PluginSourceKind {
  if (plugin.source === "manual") return "manual";
  if (plugin.source === "market") return market?.official || plugin.id.startsWith("@fuyu/") ? "official" : "market";
  return "local";
}

function dependencyMapOf(plugin: PluginStatus, installed: InstalledMarketPlugin | undefined): { requires?: Record<string, string>; enhances?: Record<string, string> } {
  const requires = plugin.requires && Object.keys(plugin.requires).length > 0
    ? plugin.requires
    : installed?.requires && Object.keys(installed.requires).length > 0
      ? installed.requires
      : undefined;
  const enhancesFromStatus = Array.isArray(plugin.enhances) && plugin.enhances.length > 0
    ? Object.fromEntries(plugin.enhances.map((item) => [item.id, item.range]))
    : undefined;
  const enhances = enhancesFromStatus ?? (installed?.enhances && Object.keys(installed.enhances).length > 0 ? installed.enhances : undefined);
  return { ...(requires ? { requires } : {}), ...(enhances ? { enhances } : {}) };
}

export function installedEntries(
  plugins: readonly PluginStatus[] | null,
  builtinIds: ReadonlySet<string>,
  snapshot: MarketCatalogSnapshot | null,
  context: RowContext,
  locale: string,
  sectionOwners: ReadonlySet<string> = new Set(),
): InstalledEntry[] {
  const marketByName = new Map((snapshot?.plugins ?? []).map((item) => [item.name, item]));
  const installedById = new Map((snapshot?.installed ?? []).map((item) => [item.id, item]));
  const named: RowContext = {
    ...context,
    nameRequired: (id) => {
      const listed = marketByName.get(id);
      const known = plugins?.find((plugin) => plugin.id === id);
      return { title: known ? titleOf(known, listed, installedById.get(id), locale) : localized(listed?.displayName, locale) ?? id, listed: listed !== undefined };
    },
  };
  return (plugins ?? [])
    .filter((plugin) => isExternalPlugin(plugin, builtinIds))
    .map((plugin) => {
      const market = marketByName.get(plugin.id);
      const installed = installedById.get(plugin.id);
      const source = sourceOf(plugin, market);
      const revocation = market?.revocation ?? installed?.revocation ?? null;
      const reach = installed?.reach ?? null;
      const settings = pluginSettingsKnown(reach, sectionOwners.has(plugin.id));
      return {
        id: plugin.id,
        plugin,
        market,
        title: titleOf(plugin, market, installed, locale),
        icons: iconSources(packageIconUrl(plugin.id, installed?.icon), market?.icon),
        description: localized(market?.description, locale) ?? localized(installed?.description, locale),
        version: installed?.version ?? market?.installedVersion ?? null,
        publisher: source === "official" ? null : market?.publisher.github ?? (plugin.id.includes("/") ? plugin.id.split("/")[0].replace(/^@/, "") : null),
        source,
        managed: plugin.source === "market" || plugin.source === "manual",
        removable: plugin.source === "market" || plugin.source === "manual" || plugin.source === "dev" || plugin.source === "file",
        enabled: stateOf(plugin) !== "disabled",
        revocation,
        status: pluginRowStatus(plugin, market, named, revocation),
        reach,
        marketVersion: newestMarketVersion(market),
        settings,
        places: pluginPlaces(reach, settings),
        setup: pluginSetupNeed(plugin, context.live, locale),
        signature: installed?.signature ?? null,
        unreviewed: plugin.source === "market" && Boolean(installed?.origin),
        ...dependencyMapOf(plugin, installed),
      };
    })
    .sort((a, b) => a.title.localeCompare(b.title, locale));
}

export function problemsFirst(entries: readonly InstalledEntry[]): InstalledEntry[] {
  const rank = (entry: InstalledEntry) => (entry.status.dot === "bad" ? 0 : entry.status.attention ? 1 : 2);
  return [...entries].sort((a, b) => rank(a) - rank(b));
}

export function countEntries(entries: readonly InstalledEntry[]): Record<InstalledFilter, number> {
  return {
    all: entries.length,
    on: entries.filter((entry) => entry.enabled).length,
    off: entries.filter((entry) => !entry.enabled).length,
    attention: entries.filter((entry) => entry.status.attention).length,
  };
}

export function matchesEntry(entry: InstalledEntry, filter: InstalledFilter, query: string): boolean {
  if (filter === "on" && !entry.enabled) return false;
  if (filter === "off" && entry.enabled) return false;
  if (filter === "attention" && !entry.status.attention) return false;
  const q = query.trim().toLowerCase().replace(/[\s_-]+/g, "");
  if (!q) return true;
  const haystack = [entry.id, entry.title, entry.description, entry.publisher, entry.market?.displayName.en, entry.market?.displayName["zh-CN"]]
    .filter(Boolean).join(" ").toLowerCase().replace(/[\s_-]+/g, "");
  return haystack.includes(q);
}
