import { useCallback, useEffect, useRef, useState } from "react";
import { errorCode } from "../../core/connection.ts";
import {
  readShot,
  readSnapshot,
  readStatus,
  readStop,
  readWindows,
  type DesktopAction,
  type DesktopNode,
  type DesktopShot,
  type DesktopSnapshot,
  type DesktopStatus,
  type DesktopWindow,
} from "../../core/desktopView.ts";
import { BUILTINS } from "../../core/surfaces.ts";
import { surfaceCall } from "../computer/useSurfaces.ts";

const AFTER_ACT_MS = 500;
const call = (method: string, params?: Record<string, unknown>) => surfaceCall(BUILTINS.desktop, method, params);

export type Notice = { kind: "info" | "warn" | "error"; key: string };

export function useDesktopView(enabled: boolean, confirm?: () => Promise<boolean>) {
  const confirmRef = useRef(confirm);
  confirmRef.current = confirm;
  const [status, setStatus] = useState<DesktopStatus | null>(null);
  const [windows, setWindows] = useState<DesktopWindow[] | null>(null);
  const [current, setCurrent] = useState<DesktopWindow | null>(null);
  const [shot, setShot] = useState<DesktopShot | null>(null);
  const [snap, setSnap] = useState<DesktopSnapshot | null>(null);
  const [picked, setPicked] = useState<DesktopNode | null>(null);
  const [loading, setLoading] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [lastError, setLastError] = useState<string | null>(null);
  const looking = useRef<number | null>(null);

  const fail = useCallback((failure: unknown) => {
    const code = errorCode(failure);
    setLastError(code);
    setNotice({ kind: "error", key: code });
    return code;
  }, []);

  const loadStatus = useCallback(async () => {
    try {
      setStatus(readStatus(await call("status")));
    } catch (failure) {
      fail(failure);
    }
  }, [fail]);

  const loadList = useCallback(async () => {
    try {
      const [state, listed] = await Promise.all([call("status"), call("windows")]);
      setStatus(readStatus(state));
      setWindows(readWindows(listed));
      setLastError(null);
    } catch (failure) {
      fail(failure);
    }
  }, [fail]);

  const look = useCallback(
    async (windowId: number) => {
      setLoading(true);
      try {
        const [image, tree, state] = await Promise.allSettled([call("capture", { windowId }), call("snapshot", { windowId }), call("status")]);
        if (looking.current !== windowId) return;
        if (state.status === "fulfilled") setStatus(readStatus(state.value));
        if (image.status === "fulfilled") setShot(readShot(image.value));
        if (tree.status === "fulfilled") setSnap(readSnapshot(tree.value));
        const failed = [image, tree].find((result) => result.status === "rejected");
        if (failed && failed.status === "rejected") fail(failed.reason);
        else setLastError(null);
      } finally {
        if (looking.current === windowId) setLoading(false);
      }
    },
    [fail],
  );

  const open = useCallback(
    (window: DesktopWindow) => {
      looking.current = window.windowId;
      setCurrent(window);
      setShot(null);
      setSnap(null);
      setPicked(null);
      setNotice(null);
      void look(window.windowId);
    },
    [look],
  );

  const close = useCallback(() => {
    looking.current = null;
    setCurrent(null);
    setShot(null);
    setSnap(null);
    setPicked(null);
    setNotice(null);
    void loadList();
  }, [loadList]);

  const refresh = useCallback(() => {
    if (current) void look(current.windowId);
  }, [current, look]);

  const act = useCallback(
    async (node: DesktopNode, action: DesktopAction, value?: string) => {
      if (!snap || !current) return false;
      if (confirmRef.current && !(await confirmRef.current())) return false;
      const windowId = current.windowId;
      try {
        await call("act", { windowId, generationId: snap.generationId, ref: node.ref, action, ...(value === undefined ? {} : { value }) });
        setNotice({ kind: "info", key: "dvDone" });
        setPicked(null);
        await new Promise((resolve) => setTimeout(resolve, AFTER_ACT_MS));
        if (looking.current === windowId) void look(windowId);
        return true;
      } catch (failure) {
        const code = errorCode(failure);
        if (code === "STALE_REF") {
          setPicked(null);
          await look(windowId);
          setNotice({ kind: "warn", key: "dvStale" });
          return false;
        }
        fail(failure);
        if (code === "STOPPED" || code === "COMPUTER_NOT_GRANTED" || code === "SCREEN_LOCKED") void loadStatus();
        return false;
      }
    },
    [snap, current, look, fail, loadStatus],
  );

  const stop = useCallback(async () => {
    try {
      const until = readStop(await call("stop"));
      setStatus((state) => (state ? { ...state, stoppedUntil: until } : { available: true, canAct: false, stoppedUntil: until }));
      setPicked(null);
      setLastError(null);
      setNotice(until > Date.now() ? null : { kind: "warn", key: "dvStoppedNotice" });
    } catch (failure) {
      fail(failure);
    }
  }, [fail]);

  useEffect(() => {
    if (enabled) void loadList();
  }, [enabled, loadList]);

  return { status, windows, current, shot, snap, picked, loading, notice, lastError, setPicked, setNotice, open, close, refresh, act, stop, reload: loadList };
}
