import { useCallback, useEffect, useRef, useState } from "react";
import type { MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { useErrorText } from "../../i18n";
import { firstFetchStep, settledFirstFetch, timedOutAfterShowing, type FirstFetchPhase } from "./marketFirstOpen";
import { marketClient } from "./pluginMarketActions";

export interface PluginMarketCatalog {
  snapshot: MarketCatalogSnapshot | null;
  failure: string | null;
  refreshing: boolean;
  reload: () => void;
  refresh: () => void;
  replace: (next: MarketCatalogSnapshot) => void;
}

export function usePluginMarketCatalog(connected: boolean, { fetchWhenEmpty = false }: { fetchWhenEmpty?: boolean } = {}): PluginMarketCatalog {
  const errorText = useErrorText();
  const [snapshot, setSnapshot] = useState<MarketCatalogSnapshot | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const firstFetch = useRef<FirstFetchPhase>("idle");
  const refresh = useCallback(() => {
    if (!connected) return;
    const started = firstFetch.current;
    setRefreshing(true);
    void marketClient
      .refresh()
      .then((next) => {
        firstFetch.current = "done";
        setSnapshot(next);
        setFailure(null);
      })
      .catch((error: unknown) => {
        if (timedOutAfterShowing(started, firstFetch.current, error)) return;
        if (firstFetch.current === "pending") firstFetch.current = "failed";
        setFailure(errorText(error));
      })
      .finally(() => setRefreshing(false));
  }, [connected, errorText]);
  const reload = useCallback(() => {
    if (!connected) return;
    void marketClient
      .catalog()
      .then((next) => {
        firstFetch.current = settledFirstFetch(firstFetch.current, next);
        const step = fetchWhenEmpty ? firstFetchStep(firstFetch.current, next) : "show";
        if (step === "hold") return;
        if (step === "fetch") {
          firstFetch.current = "pending";
          refresh();
          return;
        }
        setSnapshot(next);
        if (step === "show") setFailure(null);
      })
      .catch((error: unknown) => setFailure(errorText(error)));
  }, [connected, errorText, fetchWhenEmpty, refresh]);
  useEffect(() => {
    if (!connected) return;
    reload();
    const offWatch = windowServices.watch(reload);
    const offChanged = marketClient.on("changed", reload);
    return () => {
      offWatch();
      void offChanged();
    };
  }, [connected, reload]);
  return { snapshot, failure, refreshing, reload, refresh, replace: setSnapshot };
}
