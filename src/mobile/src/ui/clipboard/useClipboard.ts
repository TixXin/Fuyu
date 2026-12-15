import { useCallback, useEffect, useRef, useState } from "react";
import { CLIP_LIMIT, CLIPBOARD, isCaptured, isChanged, isListChange, pushedEntry, readAllowed, readClipboardMethods, readHistory, withEntry, type ClipAllowed, type ClipEntry } from "../../core/clipboardSurface.ts";
import { connection, errorCode } from "../../core/connection.ts";
import { localCache } from "../../core/localCache.ts";
import { resolveCacheBannerTime } from "../../core/localCacheFormat.ts";
import { useConnection } from "../../core/useConnection.ts";

export type ClipboardState = {
  allowed: ClipAllowed | null;
  methods: string[] | null;
  maxImageBytes: number | null;
  checked: boolean;
  items: ClipEntry[] | null;
  hidden: number;
  cachedSyncedAt: number | null;
  error: string | null;
  refreshing: boolean;
  reload: () => Promise<void>;
  mutateItems: (updater: (current: ClipEntry[]) => ClipEntry[]) => void;
  call: <T>(method: string, params?: Record<string, unknown>) => Promise<T>;
};

export function clipCall<T>(method: string, params?: Record<string, unknown>): Promise<T> {
  const client = connection.rpc;
  if (!client) return Promise.reject(Object.assign(new Error("offline"), { code: "NO_LINK" }));
  return client.request<T>("surfaces.call", { ...CLIPBOARD, method, ...(params ? { params } : {}) }, { timeoutMs: 30_000 });
}

export function useClipboard(live: boolean, limit = CLIP_LIMIT): ClipboardState {
  const { state, focusId, demo } = useConnection();
  const online = state === "online";
  const [allowed, setAllowed] = useState<ClipAllowed | null>(null);
  const [methods, setMethods] = useState<string[] | null>(null);
  const [maxImageBytes, setMaxImageBytes] = useState<number | null>(null);
  const [checked, setChecked] = useState(false);
  const [items, setItems] = useState<ClipEntry[] | null>(null);
  const [hidden, setHidden] = useState(0);
  const [cachedAt, setCachedAt] = useState<number | null>(null);
  const [lastSyncedAt, setLastSyncedAt] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const ticket = useRef(0);
  const liveLoaded = useRef(false);
  const onlineRef = useRef(online);
  onlineRef.current = online;
  const hiddenRef = useRef(0);
  hiddenRef.current = hidden;
  const focusRef = useRef(focusId);
  focusRef.current = focusId;
  const demoRef = useRef(demo);
  demoRef.current = demo;

  useEffect(() => {
    ticket.current += 1;
    liveLoaded.current = false;
    setAllowed(null);
    setMethods(null);
    setMaxImageBytes(null);
    setChecked(false);
    setItems(null);
    setHidden(0);
    setCachedAt(null);
    setLastSyncedAt(null);
    setError(null);
    if (!focusId || demo) return undefined;
    let alive = true;
    void localCache.readClipboard(focusId).then((snap) => {
      if (!alive || demoRef.current || liveLoaded.current || !snap || snap.items.length === 0) return;
      setItems(snap.items);
      setHidden(snap.hidden);
      setCachedAt(snap.syncedAt);
    });
    return () => {
      alive = false;
    };
  }, [focusId, demo]);

  useEffect(() => {
    return localCache.onCleared(() => {
      if (onlineRef.current && liveLoaded.current) return;
      liveLoaded.current = false;
      setItems(null);
      setHidden(0);
      setCachedAt(null);
      setLastSyncedAt(null);
    });
  }, []);

  const load = useCallback(async () => {
    const client = connection.rpc;
    const desktopId = focusRef.current;
    if (!client) return;
    const mine = ++ticket.current;
    try {
      const listed = await client.request("surfaces.list");
      const access = readAllowed(listed);
      const surfaceMethods = readClipboardMethods(listed);
      if (mine !== ticket.current) return;
      setAllowed(access);
      setMethods(surfaceMethods);
      setChecked(true);
      if (!access?.read) {
        liveLoaded.current = true;
        setItems(null);
        setMaxImageBytes(null);
        setCachedAt(null);
        setLastSyncedAt(null);
        setError(null);
        if (desktopId && !demoRef.current) void localCache.clearClipboard(desktopId);
        return;
      }
      const history = readHistory(await clipCall("history", { limit }));
      if (mine !== ticket.current) return;
      liveLoaded.current = true;
      setItems(history.items);
      setHidden(history.hidden);
      setMaxImageBytes(history.maxImageBytes ?? null);
      setCachedAt(null);
      setLastSyncedAt(Date.now());
      setError(null);
      if (desktopId && !demoRef.current) void localCache.saveClipboard(desktopId, history.items, history.hidden);
      if (live) await client.request("surfaces.subscribe", CLIPBOARD).catch(() => undefined);
    } catch (failure) {
      if (mine === ticket.current) setError(errorCode(failure));
    }
  }, [limit, live]);

  useEffect(() => {
    if (!online) return undefined;
    void load();
    const client = connection.rpc;
    const off = client?.on("surfaces.changed", (event) => {
      if (isListChange(event) || isChanged(event)) return void load();
      if (!isCaptured(event)) return;
      const entry = pushedEntry(event);
      if (entry) {
        setItems((current) => {
          const next = withEntry(current ?? [], entry).slice(0, limit);
          if (focusRef.current && !demoRef.current) void localCache.saveClipboard(focusRef.current, next, hiddenRef.current);
          return next;
        });
        setLastSyncedAt(Date.now());
      } else {
        void load();
      }
    });
    return () => {
      off?.();
      if (live) void client?.request("surfaces.unsubscribe", CLIPBOARD).catch(() => undefined);
    };
  }, [online, focusId, load, live, limit]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  }, [load]);

  const mutateItems = useCallback((updater: (current: ClipEntry[]) => ClipEntry[]) => {
    setItems((current) => {
      if (current === null) return null;
      const next = updater(current);
      if (focusRef.current && !demoRef.current && liveLoaded.current) {
        void localCache.saveClipboard(focusRef.current, next, hiddenRef.current);
      }
      return next;
    });
  }, []);

  return {
    allowed,
    methods,
    maxImageBytes,
    checked,
    items,
    hidden,
    cachedSyncedAt: resolveCacheBannerTime({ online, cachedAt, lastSyncedAt, isDemo: demo }),
    error,
    refreshing,
    reload,
    mutateItems,
    call: clipCall,
  };
}
