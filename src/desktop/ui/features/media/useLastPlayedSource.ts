import { useCallback, useEffect, useRef, useState } from "react";
import { LAST_PLAYED_SOURCE_STORAGE_KEY, loadLastPlayedSource, saveLastPlayedSource } from "./storage";

export function useLastPlayedSource() {
  const [lastPlayed, setLastPlayed] = useState(loadLastPlayedSource);
  const emptied = useRef<{ stored: string | null } | null>(null);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key !== LAST_PLAYED_SOURCE_STORAGE_KEY) return;
      emptied.current = null;
      setLastPlayed(loadLastPlayedSource());
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  const rememberPlayed = useCallback((id: string | null) => {
    saveLastPlayedSource(id);
    setLastPlayed(id);
  }, []);

  const noteListSize = useCallback((size: number) => {
    if (size === 0) {
      emptied.current ??= { stored: loadLastPlayedSource() };
      return;
    }
    const mark = emptied.current;
    emptied.current = null;
    if (mark && mark.stored === loadLastPlayedSource()) rememberPlayed(null);
  }, [rememberPlayed]);

  const forgetEmptyList = useCallback(() => {
    emptied.current = null;
  }, []);

  return { lastPlayed, rememberPlayed, noteListSize, forgetEmptyList };
}
