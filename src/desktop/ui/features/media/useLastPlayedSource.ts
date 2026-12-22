import { useCallback, useEffect, useState } from "react";
import { LAST_PLAYED_SOURCE_STORAGE_KEY, loadLastPlayedSource, saveLastPlayedSource } from "./storage";

export function useLastPlayedSource() {
  const [lastPlayed, setLastPlayed] = useState(loadLastPlayedSource);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === LAST_PLAYED_SOURCE_STORAGE_KEY) setLastPlayed(loadLastPlayedSource());
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  const rememberPlayed = useCallback((id: string | null) => {
    saveLastPlayedSource(id);
    setLastPlayed(id);
  }, []);

  return [lastPlayed, rememberPlayed] as const;
}
