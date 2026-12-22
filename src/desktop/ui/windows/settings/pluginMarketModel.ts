import type { MarketCatalogBundle, MarketCatalogPlugin, MarketCatalogSnapshot, MarketCurationTier, MarketInstallProgress, MarketLocalizedText, MarketPluginKind, MarketVersionCandidate } from "@fuyu/plugin-services";
import type { PluginCapabilityKind, PluginMarketScope, PluginMarketSort, PluginMarketSurface, SettingsPluginMarketText } from "../../i18n/sections/settings/pluginMarket";
import { pluginAbilities, type PluginInjectList } from "./pluginAbilities.ts";
import { marketActionCandidate } from "./pluginRowStatus.ts";

export interface PluginCapabilities {
  network: readonly string[];
  nodeApis: readonly string[];
  replaces: readonly string[];
  inject?: PluginInjectList | null;
  permissions?: readonly string[] | null;
}

export interface CapabilityItem {
  kind: PluginCapabilityKind;
  detail: string[];
  sensitive: boolean;
}

export interface CategoryCount {
  id: string;
  count: number;
}

export const MAX_MARKET_SCREENSHOTS = 6;
const EMPTY_NAMES: ReadonlySet<string> = new Set();

export function bundledPluginNames(bundles: readonly MarketCatalogBundle[] | null | undefined): ReadonlySet<string> {
  if (!bundles || bundles.length === 0) return EMPTY_NAMES;
  const names = new Set<string>();
  for (const bundle of bundles) {
    for (const member of bundle.members) names.add(member.name);
  }
  return names;
}

export function hasPluginDescription(plugin: MarketCatalogPlugin): boolean {
  return Boolean(plugin.description?.["zh-CN"]?.trim() || plugin.description?.en?.trim());
}

export function pluginCurationTier(plugin: MarketCatalogPlugin): MarketCurationTier {
  if (plugin.official) return "official";
  const tier = plugin.curation?.tier;
  if (tier === "recommended" || tier === "verified" || tier === "community") return tier;
  return "community";
}

export function pluginInstalls(plugin: MarketCatalogPlugin): number | null {
  const count = plugin.stats?.installs;
  return typeof count === "number" && Number.isSafeInteger(count) && count >= 0 ? count : null;
}

export function formatInstallCount(count: number, locale: string): string {
  if (count >= 10000 && locale !== "en") {
    const wan = count / 10000;
    return `${wan >= 100 ? Math.round(wan) : Number(wan.toFixed(1))}万`;
  }
  if (count >= 1000) {
    const kilo = count / 1000;
    return `${kilo >= 100 ? Math.round(kilo) : Number(kilo.toFixed(1))}k`;
  }
  return String(count);
}

export function isCuratedPlugin(plugin: MarketCatalogPlugin, bundledNames: ReadonlySet<string> = EMPTY_NAMES): boolean {
  if (plugin.blocked || plugin.revoked) return false;
  const action = marketActionCandidate(plugin);
  if (!plugin.installedVersion && !action) return false;
  const candidate = action?.candidate ?? offeredCandidate(plugin);
  if (plugin.origin) return !candidate?.warned;
  if (candidate && (candidate.warned || candidate.confirmation.unreviewed)) return false;
  if (plugin.official || plugin.installedVersion) return true;
  if (!hasPluginDescription(plugin)) return false;
  const tier = pluginCurationTier(plugin);
  if (tier === "recommended" || tier === "verified") return true;
  return !candidate?.fresh || bundledNames.has(plugin.name);
}

export function pluginSlots(plugin: MarketCatalogPlugin): readonly string[] {
  if (Array.isArray(plugin.slots) && plugin.slots.length > 0) return plugin.slots;
  const candidate = offeredCandidate(plugin);
  return candidate?.confirmation?.slots ?? [];
}

export function pluginSurfaceKind(plugin: MarketCatalogPlugin): MarketPluginKind {
  if (plugin.kind === "island" || plugin.kind === "desktop-widget" || plugin.kind === "hybrid") {
    return plugin.kind;
  }
  const slots = pluginSlots(plugin);
  const hasDesktopSlot = slots.includes("desktop.widget/v1");
  const hasWidgetSlot = hasDesktopSlot || slots.includes("island.widget/v1");
  const hasIslandOnlySlot = slots.some((slot) =>
    slot === "island.page/v1" || slot === "island.collapsed/v1" || slot === "island.header/v1" || slot === "side-dock.action/v1",
  );
  if (hasDesktopSlot && !hasIslandOnlySlot) return "desktop-widget";
  if (hasWidgetSlot) return "hybrid";
  return "island";
}

export function isDesktopWidgetPlugin(plugin: MarketCatalogPlugin): boolean {
  const kind = pluginSurfaceKind(plugin);
  return kind === "desktop-widget" || kind === "hybrid";
}

function isDesktopServiceName(name: string): boolean {
  return name === "fuyu.desktop-widgets/v1" || name.startsWith("desktop.") || name.startsWith("fuyu.desktop-");
}

export function isDesktopCapabilityPlugin(plugin: MarketCatalogPlugin): boolean {
  if (pluginSlots(plugin).some((slot) => slot.startsWith("desktop."))) return true;
  const confirmation = offeredCandidate(plugin)?.confirmation;
  if (!confirmation) return false;
  const services = [
    ...confirmation.provides,
    ...confirmation.replaces,
    ...(confirmation.inject?.required ?? []),
    ...(confirmation.inject?.optional ?? []),
  ];
  if (services.some(isDesktopServiceName)) return true;
  return (confirmation.permissions ?? []).some(
    (perm) => perm === "settings:desktop-widgets" || (perm.startsWith("desktop:") && perm !== "desktop:bounds"),
  );
}

export function isIslandMarketPlugin(plugin: MarketCatalogPlugin): boolean {
  return pluginSurfaceKind(plugin) !== "desktop-widget";
}

export function filterPluginsBySurface(
  plugins: readonly MarketCatalogPlugin[],
  surface: PluginMarketSurface,
): MarketCatalogPlugin[] {
  if (surface === "desktop-widget") return plugins.filter((plugin) => isDesktopWidgetPlugin(plugin) || isDesktopCapabilityPlugin(plugin));
  if (surface === "island") return plugins.filter(isIslandMarketPlugin);
  return [];
}

export function filterPluginsByScope(
  plugins: readonly MarketCatalogPlugin[],
  scope: PluginMarketScope,
  bundledNames: ReadonlySet<string> = EMPTY_NAMES,
): MarketCatalogPlugin[] {
  if (scope === "all") return [...plugins];
  return plugins.filter((plugin) => isCuratedPlugin(plugin, bundledNames));
}

export function includeUpdatablePlugins(
  plugins: readonly MarketCatalogPlugin[],
  scopedPlugins: readonly MarketCatalogPlugin[],
): MarketCatalogPlugin[] {
  const seen = new Set(scopedPlugins.map((plugin) => plugin.name));
  const extra = plugins.filter((plugin) => !seen.has(plugin.name) && hasUpdate(plugin));
  return extra.length > 0 ? [...scopedPlugins, ...extra] : [...scopedPlugins];
}

const GITHUB_LOGIN = /^[A-Za-z0-9](?:[A-Za-z0-9]|-(?=[A-Za-z0-9])){0,38}$/;

const RUN_PROGRAMS = new Set(["child_process"]);
const FILES = new Set(["fs", "fs/promises"]);
const LOW_LEVEL = new Set(["worker_threads", "cluster", "vm"]);

export function localized(value: MarketLocalizedText | Record<string, string> | string | null | undefined, locale: string, fallback: string): string {
  if (!value) return fallback;
  if (typeof value === "string") return value || fallback;
  const record = value as Record<string, string | undefined>;
  return (locale === "en" ? record.en : record["zh-CN"]) || record["zh-CN"] || record.en || fallback;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

export function capabilityItems(caps: PluginCapabilities): CapabilityItem[] {
  const modules = caps.nodeApis.map((api) => api.replace(/^node:/, ""));
  const pick = (set: ReadonlySet<string>) => modules.filter((name) => set.has(name));
  const plain = modules.filter((name) => !RUN_PROGRAMS.has(name) && !FILES.has(name) && !LOW_LEVEL.has(name));
  const items: CapabilityItem[] = [];
  const add = (kind: PluginCapabilityKind, detail: string[], sensitive: boolean) => {
    if (detail.length > 0) items.push({ kind, detail, sensitive });
  };
  const abilities = pluginAbilities(caps.inject, caps.permissions);
  add("replaces", [...caps.replaces], true);
  add("reads", abilities.reads, true);
  add("controls", abilities.controls, true);
  add("network", [...caps.network], false);
  add("runPrograms", pick(RUN_PROGRAMS), true);
  add("files", pick(FILES), true);
  add("nodeSensitive", pick(LOW_LEVEL), true);
  add("nodeApis", plain, false);
  return items;
}

export function githubAvatarUrl(login: string | null | undefined, pixels: number): string | null {
  const name = login?.trim() ?? "";
  if (!GITHUB_LOGIN.test(name)) return null;
  return `https://avatars.githubusercontent.com/${name}?s=${Math.max(16, Math.round(pixels))}`;
}

export function installFraction(progress: MarketInstallProgress | null): number | null {
  if (!progress || progress.steps < 1) return null;
  const step = Math.min(Math.max(progress.step, 1), progress.steps);
  let within = 1;
  if (progress.phase === "download") {
    if (!progress.total || progress.total <= 0) return null;
    within = Math.min(progress.received / progress.total, 1);
  }
  return Math.min(Math.max((step - 1 + within) / progress.steps, 0), 1);
}

export function installProgressText(progress: MarketInstallProgress, text: SettingsPluginMarketText["confirm"]["progress"], nameOf: (id: string) => string): string {
  if (progress.plugin !== progress.name && progress.phase !== "start") return text.dependency(nameOf(progress.plugin), progress.step, progress.steps);
  if (progress.phase === "download") return text.download(formatBytes(progress.received), progress.total ? formatBytes(progress.total) : null);
  return progress.phase === "install" ? text.install : text.start;
}

export function offeredCandidate(plugin: MarketCatalogPlugin): MarketVersionCandidate | null {
  return marketActionCandidate(plugin)?.candidate ?? plugin.install ?? plugin.manual ?? plugin.autoUpdate ?? null;
}

export function hasUpdate(plugin: MarketCatalogPlugin): boolean {
  if (!plugin.installedVersion || plugin.blocked || plugin.revoked) return false;
  const action = marketActionCandidate(plugin);
  return Boolean(action?.isUpdate && action.candidate.version !== plugin.installedVersion);
}

export function bulkUpdatable(plugins: readonly MarketCatalogPlugin[]): MarketCatalogPlugin[] {
  return plugins.filter((plugin) => {
    const candidate = hasUpdate(plugin) ? marketActionCandidate(plugin)?.candidate : null;
    return Boolean(candidate && !candidate.trustChange && !candidate.confirmation.trustChange);
  });
}

export function revocationsUnchecked(snapshot: Pick<MarketCatalogSnapshot, "plugins" | "sources" | "revocationWarning"> | null, names: readonly string[]): "one" | "many" | null {
  if (!snapshot) return null;
  const listed = new Map(snapshot.plugins.map((plugin) => [plugin.name, plugin]));
  const warned = new Set(snapshot.sources?.filter((source) => source.revocationWarning).map((source) => source.id));
  const alongWith = (name: string) => {
    const plugin = listed.get(name);
    return [name, ...((plugin && offeredCandidate(plugin)?.confirmation.requiredPlugins) ?? [])];
  };
  const all = [...new Set(names.flatMap(alongWith))];
  const unchecked = all.some((name) => {
    const plugin = listed.get(name);
    if (!plugin) return false;
    return plugin.origin ? warned.has(plugin.origin.id) : Boolean(snapshot.revocationWarning);
  });
  if (!unchecked) return null;
  return all.length > 1 ? "many" : "one";
}

export function isFirstFromPublisher(plugin: MarketCatalogPlugin, plugins: readonly MarketCatalogPlugin[]): boolean {
  if (plugin.official || plugin.installedVersion) return false;
  const publisher = plugin.publisher.github.toLowerCase();
  if (!publisher) return false;
  return !plugins.some((other) => other.name !== plugin.name && other.installedVersion && other.publisher.github.toLowerCase() === publisher);
}

export function primaryCategory(plugin: MarketCatalogPlugin): string | null {
  return plugin.categories[0] ?? null;
}

export function inCategory(plugin: MarketCatalogPlugin, id: string): boolean {
  return primaryCategory(plugin) === id;
}

export function categoryCounts(plugins: readonly MarketCatalogPlugin[]): CategoryCount[] {
  const counts = new Map<string, number>();
  for (const plugin of plugins) {
    const id = primaryCategory(plugin);
    if (id) counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  return [...counts].map(([id, count]) => ({ id, count })).sort((a, b) => b.count - a.count);
}

export function categoryNameMap(plugins: readonly MarketCatalogPlugin[], categoryName: (id: string) => string): Record<string, string> {
  return Object.fromEntries([...new Set(plugins.flatMap((plugin) => plugin.categories))].map((id) => [id, categoryName(id)]));
}

function rank(plugin: MarketCatalogPlugin): number {
  if (plugin.blocked || (plugin.revoked && !plugin.installedVersion)) return 6;
  if (plugin.installedVersion && !hasUpdate(plugin)) return 4;
  if (!marketActionCandidate(plugin) && !plugin.installedVersion) return 5;
  const tier = pluginCurationTier(plugin);
  if (tier === "official") return 0;
  if (tier === "recommended") return 1;
  if (tier === "verified") return 2;
  return 3;
}

const DAY = 24 * 60 * 60 * 1000;
export const WEEKLY_NEW_DAYS = 7;
export const RECENT_UPDATE_DAYS = 7;
export const NEW_LISTING_DAYS = 14;
export const MARKET_SETTLE_DAYS = 30;

function timeOf(at: string | null | undefined): number | null {
  const time = at ? Date.parse(at) : NaN;
  return Number.isFinite(time) ? time : null;
}

function publishedAt(plugin: MarketCatalogPlugin): number {
  return timeOf(offeredCandidate(plugin)?.publishedAt) ?? 0;
}

function firstListedAt(plugin: MarketCatalogPlugin): number {
  return timeOf(plugin.firstPublishedAt) ?? publishedAt(plugin);
}

function newestAt(plugin: MarketCatalogPlugin): number {
  return Math.max(firstListedAt(plugin), publishedAt(plugin));
}

function isMarketSettled(marketSince: string | null | undefined, now: number): boolean {
  const since = timeOf(marketSince);
  return since !== null && now - since >= MARKET_SETTLE_DAYS * DAY;
}

export function newListings(plugins: readonly MarketCatalogPlugin[], marketSince: string | null | undefined, now: number): ReadonlySet<string> {
  if (!isMarketSettled(marketSince, now)) return new Set();
  return new Set(plugins.flatMap((plugin) => {
    if (plugin.revoked || plugin.blocked) return [];
    const first = timeOf(plugin.firstPublishedAt);
    return first !== null && first <= now && now - first < NEW_LISTING_DAYS * DAY ? [plugin.name] : [];
  }));
}

export function weeklyNewPlugins(plugins: readonly MarketCatalogPlugin[], marketSince: string | null | undefined, now: number): MarketCatalogPlugin[] {
  if (!isMarketSettled(marketSince, now)) return [];
  return plugins
    .flatMap((plugin, index) => {
      if (plugin.revoked || plugin.blocked) return [];
      const first = timeOf(plugin.firstPublishedAt);
      return first !== null && first <= now && now - first < WEEKLY_NEW_DAYS * DAY ? [{ plugin, first, index }] : [];
    })
    .sort((a, b) => b.first - a.first || a.index - b.index)
    .map(({ plugin }) => plugin);
}

export function recentUpdates(plugins: readonly MarketCatalogPlugin[], marketSince: string | null | undefined, now: number): ReadonlyMap<string, string> {
  if (!isMarketSettled(marketSince, now)) return new Map();
  const newSet = newListings(plugins, marketSince, now);
  const map = new Map<string, string>();
  for (const plugin of plugins) {
    if (newSet.has(plugin.name) || plugin.revoked || plugin.blocked) continue;
    const first = timeOf(plugin.firstPublishedAt);
    const candidate = offeredCandidate(plugin);
    const latest = timeOf(candidate?.publishedAt);
    const version = candidate?.version;
    if (first !== null && latest !== null && version && latest > first && latest <= now && now - latest < RECENT_UPDATE_DAYS * DAY) {
      map.set(plugin.name, version);
    }
  }
  return map;
}

export function sortPlugins(plugins: readonly MarketCatalogPlugin[], sort: PluginMarketSort): MarketCatalogPlugin[] {
  const indexed = plugins.map((plugin, index) => ({ plugin, index }));
  indexed.sort((a, b) => {
    if (sort === "newest") return newestAt(b.plugin) - newestAt(a.plugin) || firstListedAt(b.plugin) - firstListedAt(a.plugin) || a.index - b.index;
    if (sort === "recent") return publishedAt(b.plugin) - publishedAt(a.plugin) || a.index - b.index;
    const rankDiff = rank(a.plugin) - rank(b.plugin);
    if (rankDiff !== 0) return rankDiff;
    const aInstalls = pluginInstalls(a.plugin) ?? 0;
    const bInstalls = pluginInstalls(b.plugin) ?? 0;
    if (aInstalls > 0 || bInstalls > 0) {
      if (bInstalls !== aInstalls) return bInstalls - aInstalls;
    }
    return a.index - b.index;
  });
  return indexed.map(({ plugin }) => plugin);
}

export interface BrowseSections {
  updates: MarketCatalogPlugin[];
  fresh: MarketCatalogPlugin[];
  owned: MarketCatalogPlugin[];
}

export function browseSections(plugins: readonly MarketCatalogPlugin[], sort: PluginMarketSort): BrowseSections {
  const rest = sortPlugins(plugins.filter((plugin) => !hasUpdate(plugin)), sort);
  return {
    updates: plugins.filter(hasUpdate),
    fresh: rest.filter((plugin) => !plugin.installedVersion),
    owned: rest.filter((plugin) => Boolean(plugin.installedVersion)),
  };
}

export function formatMarketTime(timestamp: number, locale: string, now = Date.now()): string {
  const at = new Date(timestamp);
  const sameDay = at.toDateString() === new Date(now).toDateString();
  const options: Intl.DateTimeFormatOptions = sameDay ? { hour: "2-digit", minute: "2-digit", hour12: false } : { month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false };
  return at.toLocaleString(locale === "en" ? "en-GB" : "zh-CN", options);
}
