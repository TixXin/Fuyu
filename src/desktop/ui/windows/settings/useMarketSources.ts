import { useCallback, useEffect, useState } from "react";
import type { MarketSourceView } from "@fuyu/plugin-services";
import { marketClient } from "./pluginMarketActions";

export function useMarketSources() {
  const [sources, setSources] = useState<MarketSourceView[]>([]);
  const [installedFrom, setInstalledFrom] = useState<Record<string, number>>({});

  const reload = useCallback(() => {
    void marketClient.catalog().then((snapshot) => {
      setSources(snapshot.sources ?? []);
      const counts: Record<string, number> = {};
      for (const item of snapshot.installed) if (item.origin) counts[item.origin.id] = (counts[item.origin.id] ?? 0) + 1;
      setInstalledFrom(counts);
    }).catch(() => undefined);
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  return { sources, installedFrom, reload };
}
