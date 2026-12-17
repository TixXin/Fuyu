import { useCallback, useEffect, useRef, useState } from "react";
import type { DesktopKeepAwakeEvent } from "../../core/client.ts";
import { computerOf, connection, errorCode } from "../../core/connection.ts";
import { readKeepAwakeEvent, resolveDesktopKeepAwake } from "../../core/keepAwakeState.ts";
import { canRefresh } from "../../core/surfaceFreshness.ts";
import { isBuiltin, readSurfaces, type SurfaceInfo, type Target } from "../../core/surfaces.ts";
import { useConnection } from "../../core/useConnection.ts";
import { isSurfacesUnsupported, readDesktopAbout, type DesktopAbout } from "./computerState.ts";

const TIMEOUT_MS = 8_000;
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
  const snap = useConnection();
  const computer = computerOf(snap);
  const target = computer?.id ?? null;
  const epoch = computer?.epoch ?? 0;
  const online = computer?.state === "online";
  const connecting = computer?.state === "connecting";
  const [surfaces, setSurfaces] = useState<SurfaceInfo[] | null>(null);
  const [about, setAbout] = useState<DesktopAbout | null>(null);
  const [keepAwakeLive, setKeepAwakeLive] = useState<DesktopKeepAwakeEvent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [timedOut, setTimedOut] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const ticket = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const surfacesRef = useRef<SurfaceInfo[] | null>(null);
  surfacesRef.current = surfaces;

  const clearTimer = useCallback(() => {
    if (!timer.current) return;
    clearTimeout(timer.current);
    timer.current = null;
  }, []);

  useEffect(() => () => clearTimer(), [clearTimer]);

  useEffect(() => {
    clearTimer();
    ticket.current += 1;
    setSurfaces(null);
    setAbout(null);
    setKeepAwakeLive(null);
    setError(null);
    setLoading(false);
    setTimedOut(false);
  }, [target, clearTimer]);

  const load = useCallback(async () => {
    const mine = ++ticket.current;
    clearTimer();
    setLoading(true);
    setTimedOut(false);
    setError(null);
    timer.current = setTimeout(() => {
      timer.current = null;
      if (mine !== ticket.current) return;
      setLoading(false);
      setTimedOut(true);
    }, TIMEOUT_MS);

    const aboutPromise = gatewayCall("desktop.about").then(readDesktopAbout).catch(() => null);
    const listPromise = gatewayCall("surfaces.list");
    const [aboutResult, listResult] = await Promise.allSettled([aboutPromise, listPromise]);
    clearTimer();
    if (mine !== ticket.current) return;

    const nextAbout = aboutResult.status === "fulfilled" ? aboutResult.value : null;
    if (nextAbout) {
      setAbout(nextAbout);
      setKeepAwakeLive(null);
    }

    if (listResult.status === "fulfilled") {
      setSurfaces(readSurfaces(listResult.value));
      setError(null);
      setTimedOut(false);
      setLoading(false);
      return;
    }

    const code = errorCode(listResult.reason);
    if (isSurfacesUnsupported(nextAbout, code)) setSurfaces(null);
    setError(code);
    setTimedOut(false);
    setLoading(false);
  }, [clearTimer]);

  useEffect(() => {
    if (!online) {
      clearTimer();
      setKeepAwakeLive(null);
      setLoading(false);
      setTimedOut(false);
      return undefined;
    }
    void load();
    const offSurfaces = connection.rpc?.on("surfaces.changed", (event) => {
      if (isObject(event) && event.list === true) void load();
    });
    const offKeepAwake = connection.rpc?.on("desktop.keepAwake", (event) => {
      const parsed = readKeepAwakeEvent(event);
      if (parsed) setKeepAwakeLive(parsed);
    });
    return () => {
      offSurfaces?.();
      offKeepAwake?.();
    };
  }, [online, target, epoch, load, clearTimer]);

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

  const keepAwakeActive = online && resolveDesktopKeepAwake({ about, live: keepAwakeLive }).active;
  return { surfaces, about, keepAwakeActive, error, loading, timedOut, refreshing, reload, online, connecting };
}
