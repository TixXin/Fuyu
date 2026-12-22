import { useCallback, useMemo, useState } from "react";
import { askV1 } from "@fuyu/plugin-services";
import { useErrorText, useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { openExternalUrl } from "./api.ts";
import {
  buildFallbackRows,
  buildWebSearchUrl,
  DEFAULT_FALLBACKS,
  entryFallbackKey,
  fallbackKey,
  removeFallback,
  toggleEntryFallback,
  type FallbackItem,
  type FallbackRow,
} from "./fallbacks.ts";
import { loadSearchFallbacks, saveSearchFallbacks } from "./fallbackStorage.ts";
import { MARKET_SOURCE, parseMarketItemId, type MarketFocusTarget } from "./marketTarget.ts";
import type { SearchEntry } from "./match.ts";

const askClient = windowServices.get(askV1);

type FallbackHookOptions = {
  query: string;
  commandItems: readonly FallbackItem[];
  showCommands: boolean;
  runCommand: (item: Extract<FallbackItem, { kind: "command" }>, query: string) => Promise<void>;
  scoped: boolean;
  unavailable: boolean;
  collapse: () => void;
  openPage: (page: string) => void;
  openMarket?: (target?: MarketFocusTarget) => void;
  reset: () => void;
  runEntry: (entry: Pick<SearchEntry, "source" | "id" | "title">, text: string) => Promise<void>;
  setMessage: (message: string | null) => void;
};

export function useSearchFallbacks({
  query,
  commandItems,
  showCommands,
  runCommand,
  scoped,
  unavailable,
  collapse,
  openPage,
  openMarket,
  reset,
  runEntry,
  setMessage,
}: FallbackHookOptions) {
  const t = useTranslation().search;
  const errorText = useErrorText();
  const [items, setItems] = useState<FallbackItem[]>(loadSearchFallbacks);

  const fallbackKeys = useMemo(() => new Set(items.map(fallbackKey)), [items]);

  const rows = useMemo<FallbackRow[]>(() => {
    if (unavailable || scoped || !query.trim()) return [];
    return buildFallbackRows(query, showCommands ? [...items, ...commandItems] : items, {
      webTitle: t.fallbackWebTitle,
      webSubtitle: t.fallbackWebSubtitle,
      askTitle: t.fallbackAskTitle,
      askSubtitle: t.fallbackAskSubtitle,
      marketTitle: t.fallbackMarketTitle,
      marketSubtitle: t.fallbackMarketSubtitle,
      customSubtitle: t.fallbackCustomSubtitle,
      commandSubtitle: t.fallbackCommandSubtitle,
      badge: t.fallbackBadge,
    });
  }, [commandItems, items, query, scoped, showCommands, t, unavailable]);

  const isEntryFallback = useCallback(
    (entry: Pick<SearchEntry, "source" | "id">) => fallbackKeys.has(entryFallbackKey(entry.source, entry.id)),
    [fallbackKeys],
  );

  const toggleEntry = useCallback(
    (entry: Pick<SearchEntry, "source" | "id" | "title" | "subtitle" | "icon">) => {
      const next = toggleEntryFallback(items, entry);
      setItems(next.items);
      saveSearchFallbacks(next.items);
      setMessage(next.added ? t.fallbackAdded(entry.title) : t.fallbackRemoved(entry.title));
    },
    [items, setMessage, t],
  );

  const remove = useCallback(
    (row: FallbackRow) => {
      if (row.item.kind === "command") return;
      const next = removeFallback(items, row.key);
      setItems(next);
      saveSearchFallbacks(next);
      setMessage(t.fallbackRemoved(row.title));
    },
    [items, setMessage, t],
  );

  const restoreDefaults = useCallback(() => {
    const next = [...DEFAULT_FALLBACKS];
    setItems(next);
    saveSearchFallbacks(next);
    setMessage(t.fallbackRestored);
  }, [setMessage, t]);

  const runMarketEntry = useCallback(
    (entry: Pick<SearchEntry, "source" | "id">): boolean => {
      if (entry.source !== MARKET_SOURCE) return false;
      const target = parseMarketItemId(entry.id);
      if (!target) return false;
      openMarket?.(target);
      reset();
      collapse();
      return true;
    },
    [collapse, openMarket, reset],
  );

  const runFallback = useCallback(
    async (row: FallbackRow) => {
      const trimmed = query.trim();
      if (!trimmed) return;
      setMessage(null);
      try {
        const { item } = row;
        if (item.kind === "builtin") {
          if (item.id === "web") {
            await openExternalUrl(buildWebSearchUrl(trimmed));
            reset();
            collapse();
            return;
          }
          if (item.id === "ask") {
            try {
              await askClient.open({ text: trimmed });
            } catch {
              openPage("ask");
            }
            reset();
            return;
          }
          openMarket?.({ query: trimmed });
          reset();
          collapse();
          return;
        }
        if (item.kind === "url") {
          await openExternalUrl(buildWebSearchUrl(trimmed, item.urlTemplate));
          reset();
          collapse();
          return;
        }
        if (item.kind === "command") {
          await runCommand(item, trimmed);
          return;
        }
        await runEntry({ source: item.source, id: item.id, title: item.title }, trimmed);
      } catch (error) {
        setMessage(t.failed(errorText(error)));
      }
    },
    [collapse, errorText, openMarket, openPage, query, reset, runCommand, runEntry, setMessage, t],
  );

  return {
    items,
    rows,
    isEntryFallback,
    toggleEntry,
    remove,
    restoreDefaults,
    runMarketEntry,
    runFallback,
  };
}
