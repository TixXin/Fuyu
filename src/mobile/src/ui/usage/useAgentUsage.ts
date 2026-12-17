import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { readAgentUsage, supportsAgentUsage, type AgentUsageData } from "../../core/agentUsage.ts";
import { computerOf, connection, errorCode } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";

export type AgentUsageState = {
  supported: boolean;
  data: AgentUsageData | null;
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
  const target = computer?.id ?? null;
  const epoch = computer?.epoch ?? 0;
  const [raw, setRaw] = useState<unknown>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const latest = useRef(0);

  useEffect(() => {
    setRaw(null);
    setError(null);
    setLoading(false);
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
      setRaw(result);
      setError(null);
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
    loading,
    error,
    refreshing,
    reload,
  };
}
