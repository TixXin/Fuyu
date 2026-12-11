import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import { canRefresh } from "../../core/surfaceFreshness.ts";
import { isBuiltin, readSurfaces, type SurfaceInfo, type Target } from "../../core/surfaces.ts";
import { useConnection } from "../../core/useConnection.ts";

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

export function surfaceCall<T = unknown>(target: Target, method: string, params?: Record<string, unknown>): Promise<T> {
  const client = connection.rpc;
  if (!client) return Promise.reject(Object.assign(new Error("offline"), { code: "NO_LINK" }));
  return client.request<T>("surfaces.call", { ...target, method, ...(params ? { params } : {}) }, { timeoutMs: 30_000 });
}

export function gatewayCall<T = unknown>(method: string, params?: Record<string, unknown>): Promise<T> {
  const client = connection.rpc;
  if (!client) return Promise.reject(Object.assign(new Error("offline"), { code: "NO_LINK" }));
  return client.request<T>(method, params, { timeoutMs: 20_000 });
}

export function useSurfaces() {
  const online = useConnection().state === "online";
  const [surfaces, setSurfaces] = useState<SurfaceInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const ticket = useRef(0);
  const surfacesRef = useRef<SurfaceInfo[] | null>(null);
  surfacesRef.current = surfaces;

  const load = useCallback(async () => {
    const mine = ++ticket.current;
    try {
      const listed = readSurfaces(await gatewayCall("surfaces.list"));
      if (mine !== ticket.current) return;
      setSurfaces(listed);
      setError(null);
    } catch (failure) {
      if (mine === ticket.current) setError(errorCode(failure));
    }
  }, []);

  useEffect(() => {
    if (!online) return undefined;
    void load();
    return connection.rpc?.on("surfaces.changed", (event) => {
      if (isObject(event) && event.list === true) void load();
    });
  }, [online, load]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    const current = surfacesRef.current ?? [];
    await Promise.all(
      current
        .filter((item) => !isBuiltin(item.plugin) && item.allowed.read && canRefresh(item.methods))
        .map((item) => surfaceCall({ plugin: item.plugin, surface: item.surface }, "refresh").catch(() => undefined)),
    );
    await load();
    setRefreshing(false);
  }, [load]);

  return { surfaces, error, refreshing, reload, online };
}
