import type {
  InstalledMarketPlugin,
  MarketCatalogPlugin,
  MarketCatalogSnapshot,
  MarketPendingBuiltinMigration,
  MarketPendingBuiltinMigrationPhase,
} from "@fuyu/plugin-services";
import type { BuiltinPluginName } from "../../i18n/sections/settings/pluginHost";
import type { BuiltinMigrationStatusKind } from "../../i18n/sections/settings/pluginMarket";
import { focusSection } from "../../lib/settings/sectionFocus.ts";
import type { SettingsCategory } from "./categories";
import { BUILTIN_PAGES } from "./pluginDisplay.ts";
import { localized } from "./pluginEntries.ts";
import { iconSources, packageIconUrl } from "./pluginIconSources.ts";

export type { BuiltinMigrationStatusKind };

const INVALID_PHASES = new Set<string>([
  "stage1-invalid",
  "untrusted-target",
  "config-corrupt",
  "state-corrupt",
  "prepare-failed",
]);

export function builtinMigrationStatusKind(phase: string): BuiltinMigrationStatusKind {
  if (phase === "stage1-verified") return "ready";
  if (phase === "stage1-pending") return "preparing";
  if (phase === "rolled-back") return "rolledBack";
  if (INVALID_PHASES.has(phase)) return "invalid";
  return "waiting";
}

export interface Stage1MigrationTarget {
  builtinId: string;
  phase: MarketPendingBuiltinMigrationPhase;
  kind: BuiltinMigrationStatusKind;
  settingsPage: SettingsCategory | null;
}

export interface StagedMigrationPluginEntry {
  id: string;
  title: string;
  description: string | null;
  version: string;
  icons: string[];
  official: boolean;
  builtinId: string;
  phase: MarketPendingBuiltinMigrationPhase;
  kind: BuiltinMigrationStatusKind;
  settingsPage: SettingsCategory | null;
  market?: MarketCatalogPlugin;
}

export function builtinSettingsPageFor(builtinId: string): SettingsCategory | null {
  return Object.prototype.hasOwnProperty.call(BUILTIN_PAGES, builtinId)
    ? BUILTIN_PAGES[builtinId as BuiltinPluginName]
    : null;
}

export function builtinDisplayName(
  builtinId: string,
  builtinNames: Readonly<Record<string, string>>,
  fallback: string,
): string {
  return Object.prototype.hasOwnProperty.call(builtinNames, builtinId) && builtinNames[builtinId]
    ? builtinNames[builtinId]
    : fallback;
}

export function readStage1Migration(
  raw: MarketPendingBuiltinMigration | null | undefined,
): Stage1MigrationTarget | null {
  if (!raw || typeof raw !== "object") return null;
  if (typeof raw.builtinId !== "string" || !raw.builtinId.trim()) return null;
  if (typeof raw.phase !== "string" || !raw.phase.trim()) return null;
  const builtinId = raw.builtinId.trim();
  const phase = raw.phase.trim() as MarketPendingBuiltinMigrationPhase;
  return {
    builtinId,
    phase,
    kind: builtinMigrationStatusKind(phase),
    settingsPage: builtinSettingsPageFor(builtinId),
  };
}

export function marketPluginStage1Migration(
  plugin: (Pick<MarketCatalogPlugin, "installedVersion" | "pendingBuiltinMigration"> & { name?: string }) | null | undefined,
  hostedPluginIds?: ReadonlySet<string>,
): Stage1MigrationTarget | null {
  if (!plugin?.installedVersion) return null;
  if (plugin.name && hostedPluginIds?.has(plugin.name)) return null;
  return readStage1Migration(plugin.pendingBuiltinMigration);
}

export function installedMarketStage1Migration(
  installed: Pick<InstalledMarketPlugin, "pendingBuiltinMigration"> | null | undefined,
  market?: (Pick<MarketCatalogPlugin, "installedVersion" | "pendingBuiltinMigration"> & { name?: string }) | null,
  hostedPluginIds?: ReadonlySet<string>,
): Stage1MigrationTarget | null {
  if (market?.name && hostedPluginIds?.has(market.name)) return null;
  return readStage1Migration(installed?.pendingBuiltinMigration) ?? marketPluginStage1Migration(market, hostedPluginIds);
}

export function stagedBuiltinMigrations(
  snapshot: MarketCatalogSnapshot | null,
  hostedPluginIds: ReadonlySet<string>,
  locale: string,
): StagedMigrationPluginEntry[] {
  if (!snapshot) return [];
  const marketByName = new Map((snapshot.plugins ?? []).map((item) => [item.name, item]));
  const seen = new Set<string>();
  const out: StagedMigrationPluginEntry[] = [];
  for (const item of snapshot.installed ?? []) {
    if (!item?.id || hostedPluginIds.has(item.id) || seen.has(item.id)) continue;
    const market = marketByName.get(item.id);
    const migration = installedMarketStage1Migration(item, market);
    if (!migration) continue;
    seen.add(item.id);
    out.push({
      id: item.id,
      title: localized(market?.displayName, locale) ?? localized(item.displayName, locale) ?? item.id,
      description: localized(market?.description, locale) ?? localized(item.description, locale),
      version: item.version,
      icons: iconSources(packageIconUrl(item.id, item.icon), market?.icon),
      official: Boolean(market?.official || item.id.startsWith("@fuyu/")),
      builtinId: migration.builtinId,
      phase: migration.phase,
      kind: migration.kind,
      settingsPage: migration.settingsPage,
      ...(market ? { market } : {}),
    });
  }
  for (const market of snapshot.plugins ?? []) {
    if (!market.installedVersion || hostedPluginIds.has(market.name) || seen.has(market.name)) continue;
    const migration = marketPluginStage1Migration(market, hostedPluginIds);
    if (!migration) continue;
    seen.add(market.name);
    out.push({
      id: market.name,
      title: localized(market.displayName, locale) ?? market.name,
      description: localized(market.description, locale),
      version: market.installedVersion,
      icons: iconSources(market.icon),
      official: market.official,
      builtinId: migration.builtinId,
      phase: migration.phase,
      kind: migration.kind,
      settingsPage: migration.settingsPage,
      market,
    });
  }
  return out.sort((a, b) => a.title.localeCompare(b.title, locale));
}

export function matchesStagedMigration(
  entry: StagedMigrationPluginEntry,
  builtinName: string,
  query: string,
): boolean {
  const q = query.trim().toLowerCase().replace(/[\s_-]+/g, "");
  if (!q) return true;
  const haystack = [
    entry.id,
    entry.title,
    entry.description,
    builtinName,
    entry.builtinId,
    entry.market?.displayName.en,
    entry.market?.displayName["zh-CN"],
  ]
    .filter(Boolean)
    .join(" ")
    .toLowerCase()
    .replace(/[\s_-]+/g, "");
  return haystack.includes(q);
}

export function openBuiltinMigrationSettings(
  builtinId: string,
  onOpenPage?: (page: SettingsCategory) => void,
): boolean {
  const page = builtinSettingsPageFor(builtinId);
  if (!page || !onOpenPage) return false;
  focusSection(builtinId);
  onOpenPage(page);
  return true;
}
