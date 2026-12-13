import { useEffect, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { loadTide, normalizeTide, saveTide, TIDE_STORAGE_KEY, tideDayKey, type TideDay } from "./tide";
import { getAgentTide, listenAgentTideUpdated } from "./tide/api";

const SAMPLE_MS = 60_000;

export function useTide(enabled: boolean): TideDay | null {
  const [tide, setTide] = useState<TideDay | null>(() => (enabled ? loadTide(Date.now()) : null));

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    const apply = (incoming: unknown) => {
      const normalized = normalizeTide(incoming, tideDayKey(Date.now()));
      saveTide(normalized);
      if (active) setTide(normalized);
    };
    const readLocal = () => {
      if (active) setTide(loadTide(Date.now()));
    };
    const fetchRemote = () => {
      void getAgentTide()
        .then((next) => apply(next))
        .catch(() => readLocal());
    };
    fetchRemote();
    const stop = visibilityInterval(fetchRemote, SAMPLE_MS);
    void listenAgentTideUpdated((next) => apply(next))
      .then((unsub) => {
        if (active) unlisten = unsub;
        else unsub();
      })
      .catch(() => undefined);
    const onStorage = (event: StorageEvent) => {
      if (event.key === TIDE_STORAGE_KEY) readLocal();
    };
    window.addEventListener("storage", onStorage);
    return () => {
      active = false;
      stop();
      unlisten?.();
      window.removeEventListener("storage", onStorage);
    };
  }, [enabled]);

  return enabled ? tide : null;
}
