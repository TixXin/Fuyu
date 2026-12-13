import { useCallback, useEffect, useState } from "react";
import { loadSongOffsets, saveSongOffsets, setSongOffset, SONG_OFFSETS_STORAGE_KEY } from "./songOffsets";

export function useSongOffset(key: string | null): [number, (ms: number) => void] {
  const [offsets, setOffsets] = useState(loadSongOffsets);

  useEffect(() => {
    const follow = (event: StorageEvent) => {
      if (event.key === null || event.key === SONG_OFFSETS_STORAGE_KEY) setOffsets(loadSongOffsets());
    };
    window.addEventListener("storage", follow);
    return () => window.removeEventListener("storage", follow);
  }, []);

  const change = useCallback(
    (ms: number) => {
      if (!key) return;
      setOffsets((current) => {
        const next = setSongOffset(current, key, ms);
        saveSongOffsets(next);
        return next;
      });
    },
    [key],
  );
  return [key ? offsets[key] ?? 0 : 0, change];
}
