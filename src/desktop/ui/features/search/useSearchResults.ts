import { useEffect, useMemo, useRef, useState } from "react";
import { searchV1, type SearchCatalogItem, type SearchLocale, type SearchQueryItem, type SearchSourceInfo } from "@fuyu/plugin-services";
import { usePinyin } from "../../lib/pinyin/usePinyin";
import { windowServices } from "../plugin-kernel/services";
import { parseInput, rankEntries, type RankedEntry, type SearchInput, type UsageMap } from "./match.ts";

const QUERY_DEBOUNCE_MS = 80;

export const searchClient = windowServices.get(searchV1);

type Catalog = { sources: SearchSourceInfo[]; items: SearchCatalogItem[] };
type Found = { seq: number; items: SearchQueryItem[]; pending: string[]; asking: boolean };

const EMPTY_CATALOG: Catalog = { sources: [], items: [] };
const EMPTY_FOUND: Found = { seq: 0, items: [], pending: [], asking: false };

export type SearchResults = {
  input: SearchInput;
  sources: SearchSourceInfo[];
  catalog: SearchCatalogItem[];
  results: RankedEntry[];
  pending: boolean;
  unavailable: boolean;
};

function useCatalog(active: boolean, openedAt: number, locale: SearchLocale) {
  const [catalog, setCatalog] = useState<Catalog>(EMPTY_CATALOG);
  const [unavailable, setUnavailable] = useState(false);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    const load = () => {
      searchClient
        .catalog({ locale })
        .then((next) => {
          if (cancelled) return;
          setCatalog(next);
          setUnavailable(false);
        })
        .catch(() => {
          if (!cancelled) setUnavailable(true);
        });
    };
    load();
    const off = searchClient.on("changed", load);
    return () => {
      cancelled = true;
      void off();
    };
  }, [active, openedAt, locale]);
  return { catalog, unavailable };
}

function useFound(active: boolean, input: SearchInput, locale: SearchLocale) {
  const [found, setFound] = useState<Found>(EMPTY_FOUND);
  const seq = useRef(0);
  useEffect(() => {
    if (!active) return;
    const off = searchClient.on("results", (event) => {
      if (event.seq !== seq.current) return;
      setFound((current) =>
        current.seq === event.seq
          ? { ...current, items: [...current.items.filter((item) => item.source !== event.source), ...event.items], pending: current.pending.filter((id) => id !== event.source) }
          : current,
      );
    });
    return () => void off();
  }, [active]);
  useEffect(() => {
    if (!active) return;
    const mine = ++seq.current;
    if (!input.text || input.itemKeyword) {
      setFound({ seq: mine, items: [], pending: [], asking: false });
      void searchClient.query({ seq: mine, text: "" }).catch(() => undefined);
      return;
    }
    const timer = window.setTimeout(() => {
      searchClient
        .query({ seq: mine, text: input.text, ...(input.source ? { source: input.source } : {}), locale })
        .then((answer) => {
          if (answer.seq !== seq.current) return;
          setFound((current) => ({ ...answer, asking: false, items: current.seq === answer.seq && current.items.length > 0 ? [...answer.items, ...current.items] : answer.items }));
        })
        .catch(() => setFound((current) => (current.seq === mine ? { ...current, asking: false } : current)));
    }, QUERY_DEBOUNCE_MS);
    setFound({ seq: mine, items: [], pending: [], asking: true });
    return () => window.clearTimeout(timer);
  }, [active, input.text, input.source, input.itemKeyword, locale]);
  return found;
}

export function useSearchResults({ active, openedAt, text, locale, usage }: { active: boolean; openedAt: number; text: string; locale: SearchLocale; usage: UsageMap }): SearchResults {
  const { catalog, unavailable } = useCatalog(active, openedAt, locale);
  const pinyin = usePinyin(active);
  const input = useMemo(() => parseInput(text, catalog.sources, catalog.items), [text, catalog]);
  const found = useFound(active, input, locale);
  const results = useMemo(
    () => rankEntries({ input, catalog: catalog.items, found: found.items, sources: catalog.sources, usage, now: Date.now(), pinyin }),
    [input, catalog, found.items, usage, pinyin],
  );
  return { input, sources: catalog.sources, catalog: catalog.items, results, pending: found.asking || found.pending.length > 0, unavailable };
}
