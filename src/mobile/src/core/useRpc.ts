import { useCallback, useEffect, useRef, useState } from "react";
import { computerOf, connection, errorCode } from "./connection.ts";
import { useConnection } from "./useConnection.ts";

export type RpcState<T> = { data: T | null; error: string | null; refreshing: boolean; reload: () => Promise<void> };

export function useRpc<T>(method: string, params: Record<string, unknown> | undefined, events: string[], enabled = true, desktopId?: string | null): RpcState<T> {
  const computer = computerOf(useConnection(), desktopId);
  const online = computer?.state === "online";
  const target = computer?.id ?? null;
  const epoch = computer?.epoch ?? 0;
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const key = JSON.stringify(params ?? null);
  const latest = useRef(0);

  useEffect(() => {
    setData(null);
    setError(null);
  }, [target]);

  const load = useCallback(async () => {
    const client = connection.rpcFor(target);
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
  }, [method, key, target]);

  const eventKey = events.join("|");
  useEffect(() => {
    if (!online || !enabled) return undefined;
    void load();
    const client = connection.rpcFor(target);
    const offs = eventKey ? eventKey.split("|").map((event) => client?.on(event, () => void load())) : [];
    return () => {
      for (const off of offs) off?.();
    };
  }, [online, enabled, load, eventKey, target, epoch]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  }, [load]);

  return { data, error, refreshing, reload };
}
