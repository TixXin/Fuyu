import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "./connection.ts";
import { useConnection } from "./useConnection.ts";

export type FleetRpc<T> = { byDesktop: Record<string, T>; failed: Record<string, string>; refreshing: boolean; reload: () => Promise<void> };

export function useFleetRpc<T>(method: string, events: string[]): FleetRpc<T> {
  const { computers } = useConnection();
  const [byDesktop, setByDesktop] = useState<Record<string, T>>({});
  const [failed, setFailed] = useState<Record<string, string>>({});
  const [refreshing, setRefreshing] = useState(false);
  const latest = useRef<Record<string, number>>({});
  const live = computers.filter((item) => item.state === "online");
  const liveKey = live.map((item) => `${item.id}:${item.epoch}`).join("|");
  const knownKey = computers.map((item) => item.id).join("|");

  const load = useCallback(
    async (id: string) => {
      const client = connection.rpcFor(id);
      if (!client) return;
      const ticket = (latest.current[id] = (latest.current[id] ?? 0) + 1);
      try {
        const result = await client.request<T>(method);
        if (ticket !== latest.current[id]) return;
        setByDesktop((current) => ({ ...current, [id]: result }));
        setFailed((current) => (id in current ? Object.fromEntries(Object.entries(current).filter(([key]) => key !== id)) : current));
      } catch (failure) {
        if (ticket === latest.current[id]) setFailed((current) => ({ ...current, [id]: errorCode(failure) }));
      }
    },
    [method],
  );

  const eventKey = events.join("|");
  useEffect(() => {
    const ids = liveKey ? liveKey.split("|").map((item) => item.slice(0, item.lastIndexOf(":"))) : [];
    const offs = ids.flatMap((id) => {
      void load(id);
      const client = connection.rpcFor(id);
      return eventKey ? eventKey.split("|").map((event) => client?.on(event, () => void load(id))) : [];
    });
    return () => {
      for (const off of offs) off?.();
    };
  }, [liveKey, eventKey, load]);

  useEffect(() => {
    const known = new Set(knownKey ? knownKey.split("|") : []);
    setByDesktop((current) => (Object.keys(current).every((id) => known.has(id)) ? current : Object.fromEntries(Object.entries(current).filter(([id]) => known.has(id)))));
  }, [knownKey]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await Promise.all(liveKey ? liveKey.split("|").map((item) => load(item.slice(0, item.lastIndexOf(":")))) : []);
    setRefreshing(false);
  }, [liveKey, load]);

  return { byDesktop, failed, refreshing, reload };
}
