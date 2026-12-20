import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { readAgentUsage, supportsAgentUsage, type AgentUsageData } from "../../core/agentUsage.ts";
import { computerOf, connection, errorCode } from "../../core/connection.ts";
import { localCache } from "../../core/localCache.ts";
import { useConnection } from "../../core/useConnection.ts";

export type AgentUsageState = {
  supported: boolean;
  data: AgentUsageData | null;
  fromCache: boolean;
  cachedAt: number | null;
  loading: boolean;
  error: string | null;
  refreshing: boolean;
  reload: (force?: boolean) => Promise<void>;
};

export function useNowTick(active: boolean, intervalMs = 30_000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [active, intervalMs]);
  return now;
}

export function useAgentUsage(
  online: boolean,
  about: { methods?: readonly string[] } | null | undefined,
  desktopId?: string | null,
): AgentUsageState {
  const supported = supportsAgentUsage(about);
  const computer = computerOf(useConnection(), desktopId);
  const target = computer?.id ?? desktopId ?? null;
  const epoch = computer?.epoch ?? 0;
  const [raw, setRaw] = useState<unknown>(() => (target ? localCache.cachedUsage(target)?.payload ?? null : null));
  const [cachedAt, setCachedAt] = useState<number | null>(() => (target ? localCache.cachedUsage(target)?.syncedAt ?? null : null));
  const [fromCache, setFromCache] = useState<boolean>(() => Boolean(target && localCache.cachedUsage(target)));
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const latest = useRef(0);
  const liveReady = useRef(false);

  useEffect(() => {
    latest.current += 1;
    liveReady.current = false;
    const mem = target ? localCache.cachedUsage(target) : null;
    setRaw(mem?.payload ?? null);
    setCachedAt(mem?.syncedAt ?? null);
    setFromCache(Boolean(mem));
    setError(null);
    setLoading(false);
    if (!target) return undefined;
    let cancelled = false;
    void localCache.readUsage(target).then((snap) => {
      if (cancelled || liveReady.current || !snap) return;
      setRaw(snap.payload);
      setCachedAt(snap.syncedAt);
      setFromCache(true);
    });
    const offClear = localCache.onCleared(() => {
      if (!liveReady.current) {
        setRaw(null);
        setCachedAt(null);
        setFromCache(false);
      }
    });
    const offDesktop = localCache.onDesktopCleared((clearedId) => {
      if (clearedId === target && !liveReady.current) {
        setRaw(null);
        setCachedAt(null);
        setFromCache(false);
      }
    });
    return () => {
      cancelled = true;
      offClear();
      offDesktop();
    };
  }, [target]);

  const fetchUsage = useCallback(async (force = false) => {
    const client = connection.rpcFor(target);
    if (!client) return;
    const ticket = ++latest.current;
    try {
      let result: unknown;
      if (force) {
        try {
          result = await client.request<unknown>("agents.usage", { refresh: true }, { timeoutMs: 60_000 });
        } catch (firstErr) {
          const code = errorCode(firstErr).toLowerCase();
          if (code === "bad_params" || code === "bad-params") {
            result = await client.request<unknown>("agents.usage", undefined, { timeoutMs: 60_000 });
          } else {
            throw firstErr;
          }
        }
      } else {
        result = await client.request<unknown>("agents.usage", undefined, { timeoutMs: 60_000 });
      }
      if (ticket !== latest.current) return;
      liveReady.current = true;
      setRaw(result);
      setFromCache(false);
      setCachedAt(null);
      setError(null);
      if (target && result && typeof result === "object") {
        void localCache.saveUsage(target, result);
      }
    } catch (failure) {
      if (ticket === latest.current) setError(errorCode(failure));
    }
  }, [target]);

  useEffect(() => {
    if (!online || !supported) return undefined;
    setLoading(true);
    void fetchUsage(false).finally(() => setLoading(false));
    const client = connection.rpcFor(target);
    const offChanged = client?.on("agents.usageChanged", () => void fetchUsage(false));
    const offAlert = client?.on("agents.quotaAlert", () => void fetchUsage(false));
    return () => {
      offChanged?.();
      offAlert?.();
    };
  }, [online, supported, fetchUsage, target, epoch]);

  const reload = useCallback(async (force = true) => {
    setRefreshing(true);
    await fetchUsage(force);
    setRefreshing(false);
  }, [fetchUsage]);

  const data = useMemo(() => (raw ? readAgentUsage(raw) : null), [raw]);
  return {
    supported,
    data,
    fromCache: fromCache || (!online && Boolean(data)),
    cachedAt: cachedAt ?? (data && !online ? data.readAt : null),
    loading,
    error,
    refreshing,
    reload,
  };
}
