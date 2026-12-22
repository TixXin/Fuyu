import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useErrorText } from "../../i18n";
import {
  addFileShelfPaths,
  clearFileShelf,
  convertFileShelfImage,
  copyFileShelfItems,
  getFileShelf,
  listenFileShelfChanged,
  openFileShelfItem,
  packFileShelfZip,
  quickLookFileShelfItem,
  removeFileShelfItems,
  revealFileShelfItem,
  setFileShelfOptions,
  shareFileShelfItems,
  startFileShelfDrag,
  toggleFileShelfPin,
  type FileShelfActionResult,
  type FileShelfActionStatus,
  type FileShelfItem,
  type FileShelfOptions,
  type FileShelfSnapshot,
  type FileShelfTransformResult,
  type ShareAnchor,
} from "./api";
import type { ImageTargetFormat } from "./convert";
import { getDropResult } from "./fileShelf";

const RECENT_DROP_MS = 1_200;
const NOTICE_MS = 3_500;
const LEFT_OUT_MS = 20_000;
const NOTHING_LEFT_OUT: readonly string[] = [];

export type FileShelfNotice = Exclude<FileShelfActionStatus, "ok">;

export type FileShelfController = ReturnType<typeof useFileShelf>;

export type FileShelfDrop = { key: number; ids: string[]; allExisting: boolean };

export type FileShelfPreferences = FileShelfOptions & { removeAfterDragOut: boolean };

export function useFileShelf(
  enabled: boolean,
  { maxItems, maxAgeDays, removeMissing, removeAfterDragOut }: FileShelfPreferences,
) {
  const errorText = useErrorText();
  const [items, setItems] = useState<FileShelfItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<FileShelfNotice | null>(null);
  const [leftOut, setLeftOut] = useState(NOTHING_LEFT_OUT);
  const [recentDrop, setRecentDrop] = useState<FileShelfDrop | null>(null);
  const [busy, setBusy] = useState(false);
  const itemsRef = useRef(items);
  useEffect(() => {
    itemsRef.current = items;
  }, [items]);
  const draggingOutRef = useRef(false);
  const busyRef = useRef(false);

  const run = useCallback(async (action: () => Promise<FileShelfSnapshot | void>) => {
    try {
      const snapshot = await action();
      if (snapshot) setItems(snapshot.items);
      setError(null);
      return snapshot;
    } catch (caught) {
      setError(errorText(caught));
      return false;
    }
  }, [errorText]);

  const refresh = useCallback(() => run(getFileShelf), [run]);

  useEffect(() => {
    if (enabled) void run(() => setFileShelfOptions({ maxItems, maxAgeDays, removeMissing }));
  }, [enabled, maxAgeDays, maxItems, removeMissing, run]);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void listenFileShelfChanged(() => void refresh())
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((caught: unknown) => console.error("Failed to listen for file shelf changes", caught));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [enabled, refresh]);

  useEffect(() => {
    if (!recentDrop) return;
    const timer = window.setTimeout(() => setRecentDrop(null), RECENT_DROP_MS);
    return () => window.clearTimeout(timer);
  }, [recentDrop]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), NOTICE_MS);
    return () => window.clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    if (leftOut.length === 0) return;
    const timer = window.setTimeout(() => setLeftOut(NOTHING_LEFT_OUT), LEFT_OUT_MS);
    return () => window.clearTimeout(timer);
  }, [leftOut]);

  const runItemAction = useCallback(async (action: () => Promise<FileShelfActionResult>) => {
    try {
      const result = await action();
      setError(null);
      setNotice(result.status === "ok" ? null : result.status);
      return result.status;
    } catch (caught) {
      setNotice(null);
      setError(errorText(caught));
      return false as const;
    }
  }, [errorText]);

  const addPaths = useCallback(async (paths: string[]) => {
    if (draggingOutRef.current || paths.length === 0) return;
    const before = itemsRef.current;
    const snapshot = await run(() => addFileShelfPaths(paths));
    if (!snapshot) return;
    const result = getDropResult(paths, before, snapshot.items);
    if (result.ids.length > 0) setRecentDrop({ key: Date.now(), ...result });
  }, [run]);

  const startDrag = useCallback(async (ids: string[]) => {
    if (draggingOutRef.current) return;
    draggingOutRef.current = true;
    try {
      await run(() => startFileShelfDrag(ids, removeAfterDragOut));
    } finally {
      draggingOutRef.current = false;
    }
  }, [removeAfterDragOut, run]);

  const runCreated = useCallback(async (action: () => Promise<FileShelfTransformResult>) => {
    if (busyRef.current) return false;
    busyRef.current = true;
    setBusy(true);
    setLeftOut(NOTHING_LEFT_OUT);
    const before = itemsRef.current;
    try {
      const result = await action();
      setItems(result.snapshot.items);
      setError(null);
      setLeftOut(result.leftOut ?? NOTHING_LEFT_OUT);
      const created = getDropResult([result.createdPath], before, result.snapshot.items);
      if (created.ids.length > 0) setRecentDrop({ key: Date.now(), ...created });
      return true;
    } catch (caught) {
      setError(errorText(caught));
      return false;
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }, [errorText]);

  const isDraggingOut = useCallback(() => draggingOutRef.current, []);

  return useMemo(() => ({
    items,
    error,
    busy,
    notice,
    leftOut,
    recentDrop,
    refresh,
    addPaths,
    startDrag,
    isDraggingOut,
    remove: (ids: string[]) => run(() => removeFileShelfItems(ids)),
    togglePin: (id: string) => run(() => toggleFileShelfPin(id)),
    clear: () => run(clearFileShelf),
    copy: async (ids: string[]) => (await run(() => copyFileShelfItems(ids))) !== false,
    open: (id: string) => run(() => openFileShelfItem(id)),
    reveal: (id: string) => run(() => revealFileShelfItem(id)),
    convertImage: (id: string, format: ImageTargetFormat) =>
      runCreated(() => convertFileShelfImage(id, format)),
    packZip: (ids: string[]) => runCreated(() => packFileShelfZip(ids)),
    quickLook: (id: string) => runItemAction(() => quickLookFileShelfItem(id)),
    share: (ids: string[], anchor?: ShareAnchor) => runItemAction(() => shareFileShelfItems(ids, anchor)),
  }), [addPaths, busy, error, isDraggingOut, items, leftOut, notice, recentDrop, refresh, run, runCreated, runItemAction, startDrag]);
}
