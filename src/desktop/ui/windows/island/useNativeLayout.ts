import { useCallback, useEffect, useRef } from "react";
import type { IslandSettings } from "../../lib/settings/types";
import * as islandApi from "./api";
import { effectiveGameTuckStyle } from "./gameMode";
import { useAutoIslandForm } from "./autoIslandForm";
import { islandFormLayout, shownIslandForm } from "./islandForm";
import { useIslandForm } from "./useIslandForm";
import { requestLayoutFrame } from "./windowSync";

function nativeLayout(settings: IslandSettings, hideTuckStrip: boolean) {
  return {
    collapsedScale: settings.collapsedScale,
    expandedScale: settings.expandedScale,
    ...islandFormLayout(settings),
    dragGrid: settings.dragGrid,
    tuckStyle: effectiveGameTuckStyle(settings.tuckStyle, hideTuckStrip),
    tuckLipHeight: settings.tuckLipHeight,
    tuckLipWidth: settings.tuckLipWidth,
  };
}

function formMotion(settings: IslandSettings) {
  return settings.islandMotion !== "none" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function useNativeLayout(settings: IslandSettings, hideTuckStrip = false) {
  const layoutSync = useRef<{
    cancelFrame: (() => void) | null;
    inFlight: boolean;
    pending: IslandSettings;
    active: IslandSettings;
    waiters: Array<() => void>;
  }>({
    cancelFrame: null,
    inFlight: false,
    pending: settings,
    active: settings,
    waiters: [],
  });
  const hideTuckStripRef = useRef(hideTuckStrip);
  hideTuckStripRef.current = hideTuckStrip;
  const syncedForm = useRef(settings.islandForm);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const deliveredRef = useRef<string | null>(null);
  useIslandForm(shownIslandForm(settings.islandForm, useAutoIslandForm()));

  const applyNativeLayout = useCallback(async (nextSettings: IslandSettings) => {
    const animate = syncedForm.current !== nextSettings.islandForm && formMotion(nextSettings);
    syncedForm.current = nextSettings.islandForm;
    const layout = nativeLayout(nextSettings, hideTuckStripRef.current);
    try {
      await islandApi.setIslandLayout({ ...layout, animate });
      deliveredRef.current = JSON.stringify(layout);
    } catch (error) {
      deliveredRef.current = null;
      console.error("Failed to sync island layout", error);
    }
  }, []);

  const flushNativeLayout = useCallback(() => {
    const syncState = layoutSync.current;

    if (syncState.inFlight) {
      return;
    }

    const nextSettings = syncState.pending;
    const batchWaiters = syncState.waiters;
    syncState.waiters = [];
    syncState.active = nextSettings;
    syncState.inFlight = true;

    void applyNativeLayout(nextSettings).finally(() => {
      const latestState = layoutSync.current;
      latestState.inFlight = false;
      for (const resolve of batchWaiters) resolve();

      if (latestState.pending !== latestState.active) {
        if (latestState.waiters.length > 0) {
          flushNativeLayout();
          return;
        }
        latestState.cancelFrame = requestLayoutFrame(() => {
          latestState.cancelFrame = null;
          flushNativeLayout();
        });
        return;
      }

      if (latestState.waiters.length > 0) {
        const sameWaiters = latestState.waiters;
        latestState.waiters = [];
        for (const resolve of sameWaiters) resolve();
      }
    });
  }, [applyNativeLayout]);

  const syncNativeLayout = useCallback(
    (nextSettings: IslandSettings) => {
      const syncState = layoutSync.current;
      if (syncState.cancelFrame !== null) {
        syncState.cancelFrame();
        syncState.cancelFrame = null;
      }
      syncState.pending = nextSettings;
      const promise = new Promise<void>((resolve) => {
        syncState.waiters.push(resolve);
      });
      if (!syncState.inFlight) {
        flushNativeLayout();
      }
      return promise;
    },
    [flushNativeLayout],
  );

  const scheduleNativeLayout = useCallback(
    (nextSettings: IslandSettings) => {
      const syncState = layoutSync.current;
      syncState.pending = nextSettings;

      if (syncState.cancelFrame !== null || syncState.inFlight) {
        return;
      }

      syncState.cancelFrame = requestLayoutFrame(() => {
        syncState.cancelFrame = null;
        flushNativeLayout();
      });
    },
    [flushNativeLayout],
  );

  const confirmNativeLayout = useCallback(() => {
    const { cancelFrame, inFlight, pending } = layoutSync.current;
    const wanted = JSON.stringify(nativeLayout(settingsRef.current, hideTuckStripRef.current));
    const coming = cancelFrame !== null || inFlight ? JSON.stringify(nativeLayout(pending, hideTuckStripRef.current)) : deliveredRef.current;
    if (wanted !== coming) scheduleNativeLayout(settingsRef.current);
  }, [scheduleNativeLayout]);

  useEffect(() => {
    scheduleNativeLayout(settings);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settings.marginY, settings.menuBarPlacement, settings.islandForm, settings.dragGrid, settings.tuckStyle, settings.tuckLipHeight, settings.tuckLipWidth, scheduleNativeLayout]);

  useEffect(() => {
    const syncState = layoutSync.current;
    return () => {
      if (syncState.cancelFrame !== null) {
        syncState.cancelFrame();
        syncState.cancelFrame = null;
      }
    };
  }, []);

  return { syncNativeLayout, confirmNativeLayout };
}
