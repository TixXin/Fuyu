import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { windowServices } from "../plugin-kernel/services";
import {
  pickCompactUsageBar,
  type CollapsedUsageBarMode,
  type CompactUsageEntry,
  type CompactUsageReading,
} from "./compactBar";
import type { UsageProvider } from "./usageRing";
import { readProviderUsage } from "./useClaudeUsage";

const REFRESH_MS = 30_000;
const NO_ENTRIES: CompactUsageEntry[] = [];

type CompactUsageOptions = {
  providers: readonly UsageProvider[];
  mode: CollapsedUsageBarMode;
  threshold: number;
  remaining: boolean;
};

export function useCompactUsageBar({ providers, mode, threshold, remaining }: CompactUsageOptions): {
  reading: CompactUsageReading | null;
  now: number;
  refresh: () => void;
} {
  const enabled = mode !== "off" && providers.length > 0;
  const [entries, setEntries] = useState<CompactUsageEntry[]>(NO_ENTRIES);
  const [now, setNow] = useState(() => Date.now());
  const [nonce, setNonce] = useState(0);
  const refreshNext = useRef(false);
  const providerKey = providers.map((provider) => provider.id).join(",");
  const providersRef = useRef(providers);
  providersRef.current = providers;

  useEffect(() => {
    if (!enabled) {
      setEntries(NO_ENTRIES);
      return;
    }
    let cancelled = false;
    const readAll = (refresh: boolean) => {
      const list = providersRef.current;
      void Promise.all(
        list.map((provider) =>
          readProviderUsage(provider.id, refresh)
            .then((result): CompactUsageEntry => ({ provider, usage: result.usage }))
            .catch((): CompactUsageEntry => ({ provider, usage: null })),
        ),
      ).then((next) => {
        if (cancelled) return;
        setEntries(next);
        setNow(Date.now());
      });
    };
    readAll(refreshNext.current);
    refreshNext.current = false;
    const stop = visibilityInterval(() => readAll(false), REFRESH_MS);
    const unwatch = windowServices.watch(() => readAll(false));
    return () => {
      cancelled = true;
      stop();
      unwatch();
    };
  }, [enabled, providerKey, nonce]);

  const refresh = useCallback(() => {
    refreshNext.current = true;
    setNonce((value) => value + 1);
  }, []);

  const reading = useMemo(
    () => (enabled ? pickCompactUsageBar(entries, now, { mode, threshold, remaining }) : null),
    [enabled, entries, now, mode, threshold, remaining],
  );

  return { reading, now, refresh };
}
