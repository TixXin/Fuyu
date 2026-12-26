import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { DEFAULT_CONFIG, type ExternalStorageConfig } from "./config.ts";
import { METHODS, TOPICS, type ExternalStorageState, type PromptAnswer } from "./types.ts";

const INITIAL: ExternalStorageState = {
  config: { ...DEFAULT_CONFIG },
  platform: "",
  drives: [],
  activeDriveId: "",
  currentPath: "",
  canGoUp: false,
  breadcrumbs: [],
  entries: [],
  clipboard: null,
  pendingPrompt: null,
  busy: false,
  ejectingDriveId: null,
  canDragOut: false,
  notice: null,
  updatedAt: 0,
};

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

export function useStorage(ctx: Context) {
  const [state, setState] = useState<ExternalStorageState>(INITIAL);
  const [error, setError] = useState<string | null>(null);

  const take = useCallback((next: ExternalStorageState) => {
    setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
  }, []);

  useEffect(() => {
    let alive = true;
    let retry: ReturnType<typeof globalThis.setTimeout> | null = null;
    const off = ctx.host.on(TOPICS.state, take);
    const load = (left: number) => {
      ctx.host.call<ExternalStorageState>(METHODS.getState).then(
        (next) => {
          if (!alive) return;
          setError(null);
          take(next);
        },
        (reason: unknown) => {
          if (!alive) return;
          if (left > 0) {
            // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
            retry = setTimeout(() => load(left - 1), 1500);
          } else {
            setError(errorText(reason));
          }
        },
      );
    };
    load(5);
    return () => {
      alive = false;
      if (retry !== null) clearTimeout(retry);
      void off();
    };
  }, [ctx, take]);

  const callState = useCallback(
    (method: string, params?: unknown) => {
      setError(null);
      ctx.host.call<ExternalStorageState>(method, params).then(take, (reason: unknown) => setError(errorText(reason)));
    },
    [ctx, take],
  );

  const saveConfig = useCallback(
    (patch: Partial<ExternalStorageConfig>) => {
      setError(null);
      setState((prev) => ({ ...prev, config: { ...prev.config, ...patch } }));
      ctx.host.call<ExternalStorageState>(METHODS.setConfig, patch).then(take, (reason: unknown) => setError(errorText(reason)));
    },
    [ctx, take],
  );

  const driveId = state.activeDriveId;

  const dragEntry = useCallback(
    (path: string) => {
      void ctx.host.call<{ dropped: boolean }>(METHODS.dragEntry, { path }).catch(() => undefined);
    },
    [ctx],
  );

  return {
    state,
    error,
    saveConfig,
    refresh: useCallback(() => callState(METHODS.refresh), [callState]),
    selectDrive: useCallback((id: string) => callState(METHODS.selectDrive, { id }), [callState]),
    navigate: useCallback((path: string) => callState(METHODS.navigate, { path }), [callState]),
    goUp: useCallback(() => callState(METHODS.goUp), [callState]),
    openEntry: useCallback((path: string) => callState(METHODS.openEntry, { path }), [callState]),
    revealEntry: useCallback((path: string) => callState(METHODS.revealEntry, { path }), [callState]),
    renameEntry: useCallback((path: string, newName: string) => callState(METHODS.renameEntry, { path, newName, driveId }), [callState, driveId]),
    copyEntry: useCallback((path: string, isDir: boolean) => callState(METHODS.copyEntry, { path, isDir, driveId }), [callState, driveId]),
    cutEntry: useCallback((path: string, isDir: boolean) => callState(METHODS.cutEntry, { path, isDir, driveId }), [callState, driveId]),
    clearClipboard: useCallback(() => callState(METHODS.clearClipboard), [callState]),
    paste: useCallback(() => callState(METHODS.paste, { driveId }), [callState, driveId]),
    deleteEntry: useCallback((path: string) => callState(METHODS.deleteEntry, { path, driveId }), [callState, driveId]),
    dragEntry,
    sendToShelf: useCallback((path: string) => callState(METHODS.sendToShelf, { path }), [callState]),
    ejectDrive: useCallback((id: string) => callState(METHODS.ejectDrive, { id }), [callState]),
    respondPrompt: useCallback(
      (driveId: string, answer: PromptAnswer) => callState(METHODS.respondPrompt, { driveId, answer }),
      [callState],
    ),
  };
}
