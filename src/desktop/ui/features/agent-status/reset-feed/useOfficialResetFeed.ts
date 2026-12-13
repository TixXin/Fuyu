import { useEffect, useState } from "react";
import { getOfficialResetFeed, listenOfficialResetFeedUpdated, type ResetFeedSnapshot } from "./api";
import { useOfficialResetSettings } from "./useOfficialResetSettings";

export function useOfficialResetFeed({ enabled }: { enabled: boolean }): ResetFeedSnapshot | null {
  const [settings] = useOfficialResetSettings();
  const [snapshot, setSnapshot] = useState<ResetFeedSnapshot | null>(null);
  const active = enabled && settings.enabled;

  useEffect(() => {
    if (!active) {
      setSnapshot(null);
      return;
    }
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void getOfficialResetFeed()
      .then((cached) => {
        if (!cancelled) setSnapshot(cached);
      })
      .catch(() => undefined);
    void listenOfficialResetFeedUpdated((next) => {
      if (!cancelled) setSnapshot(next);
    })
      .then((stop) => {
        if (!cancelled) unlisten = stop;
        else stop();
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [active]);

  return snapshot;
}
