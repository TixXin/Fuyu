import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "./connection.ts";
import { useConnection } from "./useConnection.ts";

const TIMEOUT_MS = 8_000;

export type FleetRpc<T> = {
  byDesktop: Record<string, T>;
  failed: Record<string, string>;
  loading: Record<string, boolean>;
  timedOut: Record<string, boolean>;
  refreshing: boolean;
  reload: () => Promise<void>;
};

function omitKey<T>(record: Record<string, T>, key: string): Record<string, T> {
  if (!(key in record)) return record;
  return Object.fromEntries(Object.entries(record).filter(([entry]) => entry !== key));
}

function keepKeys<T>(record: Record<string, T>, allowed: Set<string>): Record<string, T> {
  if (Object.keys(record).every((key) => allowed.has(key))) return record;
  return Object.fromEntries(Object.entries(record).filter(([key]) => allowed.has(key)));
}

export function useFleetRpc<T>(method: string, events: string[]): FleetRpc<T> {
  const { computers } = useConnection();
  const [byDesktop, setByDesktop] = useState<Record<string, T>>({});
  const [failed, setFailed] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState<Record<string, boolean>>({});
  const [timedOut, setTimedOut] = useState<Record<string, boolean>>({});
  const [refreshing, setRefreshing] = useState(false);
  const latest = useRef<Record<string, number>>({});
  const timers = useRef<Record<string, ReturnType<typeof setTimeout>>>({});
  const live = computers.filter((item) => item.state === "online");
  const liveKey = live.map((item) => `${item.id}:${item.epoch}`).join("|");
  const knownKey = computers.map((item) => item.id).join("|");

  const clearTimer = useCallback((id: string) => {
    const active = timers.current[id];
    if (!active) return;
    clearTimeout(active);
    delete timers.current[id];
  }, []);

  useEffect(
    () => () => {
      for (const id of Object.keys(timers.current)) {
        clearTimeout(timers.current[id]);
        delete timers.current[id];
      }
    },
    [],
  );

  const load = useCallback(
    async (id: string) => {
      const client = connection.rpcFor(id);
      if (!client) return;
      const ticket = (latest.current[id] = (latest.current[id] ?? 0) + 1);
      clearTimer(id);
      setLoading((current) => ({ ...current, [id]: true }));
      setTimedOut((current) => omitKey(current, id));
      setFailed((current) => omitKey(current, id));
      timers.current[id] = setTimeout(() => {
        delete timers.current[id];
        if (ticket !== latest.current[id]) return;
        setLoading((current) => omitKey(current, id));
        setTimedOut((current) => ({ ...current, [id]: true }));
      }, TIMEOUT_MS);
      try {
        const result = await client.request<T>(method);
        clearTimer(id);
        if (ticket !== latest.current[id]) return;
        setByDesktop((current) => ({ ...current, [id]: result }));
        setLoading((current) => omitKey(current, id));
        setTimedOut((current) => omitKey(current, id));
        setFailed((current) => omitKey(current, id));
      } catch (failure) {
        clearTimer(id);
        if (ticket !== latest.current[id]) return;
        setLoading((current) => omitKey(current, id));
        setTimedOut((current) => omitKey(current, id));
        setFailed((current) => ({ ...current, [id]: errorCode(failure) }));
      }
    },
    [method, clearTimer],
  );

  const eventKey = events.join("|");
  useEffect(() => {
    const ids = liveKey ? liveKey.split("|").map((item) => item.slice(0, item.lastIndexOf(":"))) : [];
    const liveSet = new Set(ids);
    for (const id of Object.keys(timers.current)) if (!liveSet.has(id)) clearTimer(id);
    setLoading((current) => keepKeys(current, liveSet));
    setTimedOut((current) => keepKeys(current, liveSet));
    setFailed((current) => keepKeys(current, liveSet));
    const offs = ids.flatMap((id) => {
      void load(id);
      const client = connection.rpcFor(id);
      return eventKey ? eventKey.split("|").map((event) => client?.on(event, () => void load(id))) : [];
    });
    return () => {
      for (const off of offs) off?.();
    };
  }, [liveKey, eventKey, load, clearTimer]);

  useEffect(() => {
    const known = new Set(knownKey ? knownKey.split("|") : []);
    for (const id of Object.keys(timers.current)) if (!known.has(id)) clearTimer(id);
    setByDesktop((current) => keepKeys(current, known));
    setFailed((current) => keepKeys(current, known));
    setLoading((current) => keepKeys(current, known));
    setTimedOut((current) => keepKeys(current, known));
  }, [knownKey, clearTimer]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await Promise.all(liveKey ? liveKey.split("|").map((item) => load(item.slice(0, item.lastIndexOf(":")))) : []);
    setRefreshing(false);
  }, [liveKey, load]);

  return { byDesktop, failed, loading, timedOut, refreshing, reload };
}
