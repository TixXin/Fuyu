import { useCallback, useEffect, useRef, useState } from "react";
import { CLIP_LIMIT, CLIPBOARD, isCaptured, isChanged, isListChange, pushedEntry, readAllowed, readClipboardMethods, readHistory, withEntry, type ClipAllowed, type ClipEntry } from "../../core/clipboardSurface.ts";
import { connection, errorCode } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";

export type ClipboardState = {
  allowed: ClipAllowed | null;
  methods: string[] | null;
  maxImageBytes: number | null;
  checked: boolean;
  items: ClipEntry[] | null;
  hidden: number;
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
  const online = useConnection().state === "online";
  const [allowed, setAllowed] = useState<ClipAllowed | null>(null);
  const [methods, setMethods] = useState<string[] | null>(null);
  const [maxImageBytes, setMaxImageBytes] = useState<number | null>(null);
  const [checked, setChecked] = useState(false);
  const [items, setItems] = useState<ClipEntry[] | null>(null);
  const [hidden, setHidden] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const ticket = useRef(0);

  const load = useCallback(async () => {
    const client = connection.rpc;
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
        setItems(null);
        setMaxImageBytes(null);
        setError(null);
        return;
      }
      const history = readHistory(await clipCall("history", { limit }));
      if (mine !== ticket.current) return;
      setItems(history.items);
      setHidden(history.hidden);
      setMaxImageBytes(history.maxImageBytes ?? null);
      setError(null);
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
      if (entry) setItems((current) => withEntry(current ?? [], entry).slice(0, limit));
      else void load();
    });
    return () => {
      off?.();
      if (live) void client?.request("surfaces.unsubscribe", CLIPBOARD).catch(() => undefined);
    };
  }, [online, load, live, limit]);

  const reload = useCallback(async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  }, [load]);

  const mutateItems = useCallback((updater: (current: ClipEntry[]) => ClipEntry[]) => {
    setItems((current) => (current === null ? null : updater(current)));
  }, []);

  return { allowed, methods, maxImageBytes, checked, items, hidden, error, refreshing, reload, mutateItems, call: clipCall };
}
