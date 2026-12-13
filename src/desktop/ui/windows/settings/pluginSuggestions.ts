import type { MarketCatalogPlugin, MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { isCuratedPlugin, offeredCandidate, pluginInstalls } from "./pluginMarketModel.ts";

const SUGGESTED = 3;

function safeToSuggest(plugin: MarketCatalogPlugin): boolean {
  const candidate = offeredCandidate(plugin);
  if (!candidate || plugin.installedVersion || plugin.origin || plugin.revocation) return false;
  return isCuratedPlugin(plugin) && !candidate.confirmation.unreviewed && (plugin.official || !candidate.fresh);
}

export function suggestedPlugins(snapshot: MarketCatalogSnapshot | null): MarketCatalogPlugin[] {
  return (snapshot?.plugins ?? [])
    .filter(safeToSuggest)
    .sort((a, b) => Number(b.official) - Number(a.official) || (pluginInstalls(b) ?? 0) - (pluginInstalls(a) ?? 0))
    .slice(0, SUGGESTED);
}
