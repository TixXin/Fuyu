import { useCallback, useEffect, useState } from "react";
import { loadSourceOffsets, saveSourceOffsets, setSourceOffset, SOURCE_OFFSETS_STORAGE_KEY, type LyricsSourceOffsets } from "./sourceOffsets";

const CHANGE_EVENT = "fuyu-lyrics-source-offsets-changed";

function notifySourceOffsetsChanged() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(CHANGE_EVENT));
}

export function useSourceOffsets(): [LyricsSourceOffsets, (key: string, ms: number) => void] {
  const [offsets, setOffsets] = useState(loadSourceOffsets);

  useEffect(() => {
    const sync = () => setOffsets(loadSourceOffsets());
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === SOURCE_OFFSETS_STORAGE_KEY) sync();
    };
    window.addEventListener(CHANGE_EVENT, sync);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(CHANGE_EVENT, sync);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  const change = useCallback((key: string, ms: number) => {
    if (!key) return;
    const next = setSourceOffset(loadSourceOffsets(), key, ms);
    saveSourceOffsets(next);
    setOffsets(next);
    notifySourceOffsetsChanged();
  }, []);

  return [offsets, change];
}

export function useSourceOffset(key: string | null): [number, (ms: number) => void] {
  const [offsets, setByKey] = useSourceOffsets();
  const change = useCallback(
    (ms: number) => {
      if (!key) return;
      setByKey(key, ms);
    },
    [key, setByKey],
  );
  return [key ? offsets[key] ?? 0 : 0, change];
}
