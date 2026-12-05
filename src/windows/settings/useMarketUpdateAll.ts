import { useState } from "react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { marketClient } from "./pluginMarketActions";
import { marketActionCandidate } from "./pluginRowStatus";

export interface MarketUpdateFailure {
  name: string;
  error: unknown;
}

export function useMarketUpdateAll(onUpdated?: () => void) {
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [failures, setFailures] = useState<MarketUpdateFailure[]>([]);

  const run = async (plugins: readonly MarketCatalogPlugin[]) => {
    if (progress || plugins.length === 0) return;
    const failed: MarketUpdateFailure[] = [];
    setFailures([]);
    setProgress({ done: 0, total: plugins.length });
    for (const [index, plugin] of plugins.entries()) {
      const version = marketActionCandidate(plugin)?.candidate.version;
      try {
        await marketClient.installMarket({ name: plugin.name, ...(version ? { version } : {}) });
      } catch (error: unknown) {
        failed.push({ name: plugin.name, error });
      }
      setProgress({ done: index + 1, total: plugins.length });
    }
    setFailures(failed);
    setProgress(null);
    if (failed.length < plugins.length) onUpdated?.();
  };

  return { progress, failures, run: (plugins: readonly MarketCatalogPlugin[]) => void run(plugins) };
}
