import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import { changedTarget, type SurfaceInfo } from "../../core/surfaces.ts";
import { useConnection } from "../../core/useConnection.ts";
import { surfaceCall } from "./useSurfaces.ts";

export function useSurfaceData<T>(info: SurfaceInfo | undefined, method: string, read: (value: unknown, current: T | null) => T | null) {
  const online = useConnection().state === "online";
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reader = useRef(read);
  reader.current = read;
  const readable = Boolean(info?.allowed.read);
  const plugin = info?.plugin ?? "";
  const surface = info?.surface ?? "";
  const live = (info?.events.length ?? 0) > 0;

  const load = useCallback(async () => {
    if (!plugin || !readable) return;
    try {
      const value = await surfaceCall({ plugin, surface }, method);
      setData((current) => reader.current(value, current));
      setError(null);
    } catch (failure) {
      setError(errorCode(failure));
    }
  }, [plugin, surface, method, readable]);

  useEffect(() => {
    if (!online || !readable || !plugin) return undefined;
    void load();
    const client = connection.rpc;
    const target = { plugin, surface };
    if (live) void client?.request("surfaces.subscribe", target).catch(() => undefined);
    const off = client?.on("surfaces.changed", (event) => {
      const changed = changedTarget(event);
      if (!changed || changed.plugin !== plugin || changed.surface !== surface) return;
      const next = changed.data == null ? null : reader.current(changed.data, null);
      if (next) setData((current) => reader.current(changed.data, current));
      else void load();
    });
    return () => {
      off?.();
      if (live) void client?.request("surfaces.unsubscribe", target).catch(() => undefined);
    };
  }, [online, readable, plugin, surface, live, load]);

  const call = useCallback(
    async (name: string, params?: Record<string, unknown>) => {
      const value = await surfaceCall({ plugin, surface }, name, params);
      setData((current) => reader.current(value, current) ?? current);
      return value;
    },
    [plugin, surface],
  );

  return { data: readable ? data : null, error, reload: load, call };
}
