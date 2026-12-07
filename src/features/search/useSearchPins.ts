import { useCallback, useMemo, useState } from "react";
import type { SearchEntry } from "./match.ts";
import { isPinned, pinItem, reorderPins, resolvePinnedItems, unpinItem, type PinnedSearchItem } from "./pins.ts";
import { loadSearchPins, saveSearchPins } from "./storage.ts";

export type TogglePinOutcome = "pinned" | "unpinned" | "full";
type PinCandidate = Pick<SearchEntry, "source" | "id" | "title" | "subtitle" | "icon">;
type PinTarget = Pick<SearchEntry, "source" | "id">;

export function useSearchPins(catalog: readonly SearchEntry[]) {
  const [rawPins, setRawPins] = useState<PinnedSearchItem[]>(loadSearchPins);

  const pins = useMemo(() => resolvePinnedItems(rawPins, catalog), [rawPins, catalog]);

  const has = useCallback((entry: PinTarget) => isPinned(rawPins, entry), [rawPins]);

  const pin = useCallback((entry: PinCandidate): "pinned" | "updated" | "full" => {
    const result = pinItem(rawPins, entry, Date.now());
    if (result.full) return "full";
    setRawPins(result.pins);
    saveSearchPins(result.pins);
    return result.added ? "pinned" : "updated";
  }, [rawPins]);

  const unpin = useCallback((target: PinTarget) => {
    const next = unpinItem(rawPins, target);
    if (next.length === rawPins.length) return;
    setRawPins(next);
    saveSearchPins(next);
  }, [rawPins]);

  const toggle = useCallback((entry: PinCandidate): TogglePinOutcome => {
    if (isPinned(rawPins, entry)) {
      const next = unpinItem(rawPins, entry);
      setRawPins(next);
      saveSearchPins(next);
      return "unpinned";
    }
    const result = pinItem(rawPins, entry, Date.now());
    if (result.full) return "full";
    setRawPins(result.pins);
    saveSearchPins(result.pins);
    return "pinned";
  }, [rawPins]);

  const move = useCallback((fromIndex: number, toIndex: number) => {
    const next = reorderPins(rawPins, fromIndex, toIndex);
    if (next.every((item, index) => item === rawPins[index])) return;
    setRawPins(next);
    saveSearchPins(next);
  }, [rawPins]);

  return { pins, has, pin, unpin, toggle, move };
}
