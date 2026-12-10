import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "./connection.ts";
import { useConnection } from "./useConnection.ts";

export type RpcState<T> = { data: T | null; error: string | null; refreshing: boolean; reload: () => Promise<void> };

export function useRpc<T>(method: string, params: Record<string, unknown> | undefined, events: string[], enabled = true): RpcState<T> {
  const online = useConnection().state === "online";
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const key = JSON.stringify(params ?? null);
  const latest = useRef(0);

  const load = useCallback(async () => {
    const client = connection.rpc;
    if (!client) return;
    const ticket = ++latest.current;
    try {
      const result = await client.request<T>(method, JSON.parse(key) ?? undefined);
      if (ticket !== latest.current) return;
      setData(result);
      setError(null);
    } catch (failure) {
      if (ticket === latest.current) setError(errorCode(failure));
    }
  }, [method, key]);

  const eventKey = events.join("|");
  useEffect(() => {
    if (!online || !enabled) return undefined;
    void load();
    const client = connection.rpc;
    const offs = eventKey ? eventKey.split("|").map((event) => client?.on(event, () => void load())) : [];
    return () => {
      for (const off of offs) off?.();
    };
  }, [online, enabled, load, eventKey]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  }, [load]);

  return { data, error, refreshing, reload };
}
