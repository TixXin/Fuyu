import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { getWorkbuddyBalance } from "../../lib/agent-usage/api";
import { mayHaveBalance, readsBalance, withBalance } from "../../lib/agent-usage/balance";
import { useBuiltinConfig } from "../plugin-kernel/useBuiltinPlugins";
import { OWNER } from "./plugin/owner.ts";
import { getHoverUsage, type HoverProviderId, type HoverUsage } from "./api";
import type { HoverUsageProvider } from "./usageRing";

const REFRESH_MS = 30_000;

export function useHoverUsages(providers: readonly HoverUsageProvider[]) {
  const [items, setItems] = useState<Partial<Record<HoverProviderId, HoverUsage>>>({});
  const [now, setNow] = useState(() => Date.now());
  const [nonce, setNonce] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  const refreshNext = useRef(false);
  const key = useMemo(() => providers.map((p) => p.id).join(","), [providers]);

  useEffect(() => {
    const ids = key ? (key.split(",") as HoverProviderId[]) : [];
    if (ids.length === 0) {
      setItems({});
      return;
    }
    let cancelled = false;
    const read = (refresh: boolean) => {
      void Promise.all(
        ids.map(async (id) => {
          try {
            return [id, await getHoverUsage(id, refresh)] as const;
          } catch (error: unknown) {
            console.error(`Failed to read ${id} hover usage`, error);
            return [id, undefined] as const;
          }
        }),
      ).then((entries) => {
        if (cancelled) return;
        const next: Partial<Record<HoverProviderId, HoverUsage>> = {};
        for (const [id, value] of entries) {
          if (value) next[id] = value;
        }
        setItems(next);
        setNow(Date.now());
        setRefreshing(false);
      });
    };
    read(refreshNext.current);
    refreshNext.current = false;
    const stop = visibilityInterval(() => read(false), REFRESH_MS);
    return () => {
      cancelled = true;
      stop();
    };
  }, [key, nonce]);

  const allowed = readsBalance(useBuiltinConfig(OWNER));
  const asks = allowed && mayHaveBalance(items.workbuddy);
  const ask = useCallback((manual: boolean) => {
    if (!asks) return;
    getWorkbuddyBalance(manual).then(
      () => setNonce((value) => value + 1),
      (error: unknown) => console.error("Failed to ask for the WorkBuddy credits left", error),
    );
  }, [asks]);
  const askBalance = useCallback(() => ask(false), [ask]);

  const refresh = useCallback(() => {
    setRefreshing(true);
    refreshNext.current = true;
    setNonce((value) => value + 1);
    ask(true);
  }, [ask]);

  const shown = useMemo(
    () => (items.workbuddy ? { ...items, workbuddy: withBalance(items.workbuddy, allowed) } : items),
    [items, allowed],
  );
  return { items: shown, now, refresh, refreshing, askBalance };
}
