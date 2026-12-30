import { useCallback, useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { DEFAULT_SETTINGS } from "../../lib/settings/settings";
import { STORAGE_KEY, loadSettings, readSettingsText } from "../../lib/settings/storage";
import type { IslandSettings } from "../../lib/settings/types";
import { isMacOS } from "../../lib/platform";
import * as islandApi from "./api";
import { effectiveGameTuckStyle } from "./gameMode";
import { taskbarHidesGlass } from "./glassStatus";
import { islandMarginY } from "./islandForm";
import { drawnCornerShape } from "./islandOutline";
import { COLLAPSED_ISLAND_HEIGHT } from "./layout";
import { clearIslandPosition } from "./storage";
import type { IslandMode, NativeGlassState } from "./types";
import { useClickFocus } from "./useClickFocus";
import { useCollapseOnBlur } from "./useCollapseOnBlur";
import { useIslandOnTaskbar } from "./useIslandOnTaskbar";
import { useIslandPosition } from "./useIslandPosition";
import { readIslandGlassFrame } from "./useNativeGlassSync";
import { useNativeCatchUp } from "./useNativeCatchUp";
import { useNativeLayout } from "./useNativeLayout";
import { useSettingsPositionReset } from "./useSettingsPositionReset";
import { createExternalResizeTracker, createSingleFlightFrameQueue, resolvePositionResetSettings } from "./windowSync";

const SHOW_RETRY_DELAYS_MS = [0, 300, 1000, 3000];
const SYNC_WAIT_BEFORE_SHOW_MS = 200;
const RESIZING_CLASS = "island-resizing";

function wait(ms: number) {
  return new Promise<void>((resolve) => setTimeout(resolve, ms));
}

type InteractionSnapshot = {
  mode: islandApi.NativeIslandMode;
  settings: IslandSettings;
  expandedHeight: number;
  expandedWidth: number;
  widestWidth: number;
  collapsedWidth: number;
  collapsedHeight: number;
  previewWidth?: number;
  previewHeight?: number;
  notchRingExtra: number;
  isTucked: boolean;
  isDimmed: boolean;
  gamePassthrough: boolean;
  hideTuckStrip: boolean;
  indicatorSlim: boolean;
  glassHidden: boolean;
  backgroundColor?: string;
};

type IslandWindowOptions = {
  mode: IslandMode;
  previewOpen?: boolean;
  previewWidth?: number;
  previewHeight?: number;
  isTucked: boolean;
  isDimmed?: boolean;
  gamePassthrough?: boolean;
  hideTuckStrip?: boolean;
  indicatorSlim?: boolean;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  reloadSettings?: () => boolean;
  backgroundColor?: string;
  expandedIslandHeight: number;
  expandedIslandWidth: number;
  widestIslandWidth?: number;
  collapsedIslandWidth: number;
  collapsedIslandHeight?: number;
  notchRingExtra?: number;
  ready: boolean;
  collapseOnBlur?: boolean;
  onCollapse: () => void;
};

export function useIslandWindow({
  mode,
  previewOpen = false,
  previewWidth,
  previewHeight,
  isTucked,
  isDimmed = false,
  gamePassthrough = false,
  hideTuckStrip = false,
  indicatorSlim = false,
  settings,
  setSettings,
  reloadSettings,
  backgroundColor,
  expandedIslandHeight,
  expandedIslandWidth,
  widestIslandWidth = 0,
  collapsedIslandWidth,
  collapsedIslandHeight = COLLAPSED_ISLAND_HEIGHT,
  notchRingExtra = 0,
  ready,
  collapseOnBlur = true,
  onCollapse,
}: IslandWindowOptions) {
  const { syncNativeLayout, confirmNativeLayout } = useNativeLayout(settings, hideTuckStrip);
  const interactionFailedRef = useRef(false);
  const [interactionRetry, setInteractionRetry] = useState(0);
  const catchUp = useNativeCatchUp(reloadSettings, () => {
    confirmNativeLayout();
    if (interactionFailedRef.current) setInteractionRetry((count) => count + 1);
  });
  const { isPositionDetached, setIsPositionDetached, islandPositionRef, listeningRef, startIslandDrag } = useIslandPosition();
  const [reducedMotion, setReducedMotion] = useState(
    () => window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  const [nativeGlassState, setNativeGlassState] = useState<NativeGlassState>("disabled");
  const didShowInitialWindow = useRef(false);

  const syncNativeInteraction = useCallback(
    async ({
      mode: nextMode,
      settings: nextSettings,
      expandedHeight,
      expandedWidth,
      widestWidth,
      collapsedWidth,
      collapsedHeight,
      previewWidth: nextPreviewWidth,
      previewHeight: nextPreviewHeight,
      notchRingExtra: nextNotchRingExtra,
      isTucked: nextIsTucked,
      isDimmed: nextIsDimmed,
      gamePassthrough: nextGamePassthrough,
      hideTuckStrip: nextHideTuckStrip,
      indicatorSlim: nextIndicatorSlim,
      glassHidden,
      backgroundColor: nextBackgroundColor,
    }: InteractionSnapshot) => {
      const glassEnabled = nextSettings.appearanceMode === "liquidGlass";
      await listeningRef.current;
      try {
        const glassFrame = isMacOS && glassEnabled && nextSettings.glassBackdrop === "native"
          ? readIslandGlassFrame(false)
          : null;
        const glassState = await islandApi.setIslandInteraction({
          mode: nextMode,
          collapsedScale: nextSettings.collapsedScale,
          expandedScale: nextSettings.expandedScale,
          marginY: islandMarginY(nextSettings),
          expandedHeight,
          expandedWidth,
          widestWidth,
          collapsedWidth,
          customPosition: islandPositionRef.current,
          isTucked: nextIsTucked,
          isDimmed: nextIsDimmed,
          animatePosition: !reducedMotion,
          glassEnabled,
          glassIntensity: nextSettings.glassIntensity,
          glassTint: nextBackgroundColor ?? nextSettings.islandBackgroundColor,
          glassBackdrop: nextSettings.glassBackdrop,
          topFilletRadius: nextSettings.topFilletRadius,
          glassFrame,
          cornerRadius: nextSettings.islandCornerRadius,
          cornerShape: drawnCornerShape(nextSettings.islandCornerShape),
          monitorFollow: nextSettings.islandMonitor,
          tuckStyle: effectiveGameTuckStyle(nextSettings.tuckStyle, nextHideTuckStrip),
          tuckLipHeight: nextSettings.tuckLipHeight,
          tuckLipWidth: nextSettings.tuckLipWidth,
          gamePassthrough: nextGamePassthrough,
          collapsedHeight,
          previewWidth: nextPreviewWidth,
          previewHeight: nextPreviewHeight,
          notchRingExtra: nextNotchRingExtra,
          glassHidden,
          motionSpeed: reducedMotion ? 1 : nextSettings.islandMotionSpeed,
          hoverHaptic: nextSettings.hoverHaptic,
          hoverHapticStrength: nextSettings.hoverHapticStrength,
          indicatorSlim: nextIndicatorSlim,
        });
        interactionFailedRef.current = false;
        setNativeGlassState(glassState);
      } catch (error) {
        interactionFailedRef.current = true;
        console.error("Failed to sync island interaction", error);
        setNativeGlassState(glassEnabled ? "css-fallback" : "disabled");
      }
    },
    [islandPositionRef, listeningRef, reducedMotion],
  );

  const latestSyncRef = useRef(syncNativeInteraction);
  latestSyncRef.current = syncNativeInteraction;
  const queueRef = useRef<ReturnType<typeof createSingleFlightFrameQueue<InteractionSnapshot>> | null>(null);
  if (queueRef.current === null) {
    queueRef.current = createSingleFlightFrameQueue((item) => latestSyncRef.current(item));
  }

  const showReadyIsland = useCallback(async () => {
    if (didShowInitialWindow.current) return;
    didShowInitialWindow.current = true;
    for (const delay of SHOW_RETRY_DELAYS_MS) {
      if (delay > 0) await wait(delay);
      try {
        await islandApi.showReadyIsland();
        return;
      } catch (error) {
        console.error("Failed to show island", error);
      }
    }
    didShowInitialWindow.current = false;
  }, []);

  const minimizeIsland = useCallback(async () => {
    try {
      await islandApi.minimizeIsland();
    } catch (error) {
      console.error("Failed to minimize island", error);
    }
  }, []);

  const resetIslandPosition = useCallback(async (keepSettings = false, marginY: number = DEFAULT_SETTINGS.marginY) => {
    try {
      const readFreshStored = () => (readSettingsText() !== null ? loadSettings() : null);
      const stored = readFreshStored();
      const nextSettings: IslandSettings = keepSettings === true
        ? stored ?? settings
        : resolvePositionResetSettings(settings, stored, marginY);
      islandPositionRef.current = null;
      setIsPositionDetached(false);
      clearIslandPosition();
      if (keepSettings !== true) {
        setSettings((current) => resolvePositionResetSettings(current, readFreshStored(), marginY));
      }
      await syncNativeLayout(nextSettings);
      await islandApi.resetIslandPosition();
    } catch (error) {
      console.error("Failed to reset island position", error);
    } finally {
      catchUp();
    }
  }, [catchUp, islandPositionRef, setIsPositionDetached, setSettings, settings, syncNativeLayout]);
  useSettingsPositionReset(resetIslandPosition);

  useEffect(() => {
    const query = window.matchMedia("(prefers-reduced-motion: reduce)");
    const updateReducedMotion = () => setReducedMotion(query.matches);
    query.addEventListener("change", updateReducedMotion);
    return () => query.removeEventListener("change", updateReducedMotion);
  }, []);

  const externalSeenRef = useRef(false);
  const resizeTrackerRef = useRef<ReturnType<typeof createExternalResizeTracker> | null>(null);
  useEffect(() => {
    const tracker = createExternalResizeTracker(settings, {
      setResizing: (active) => {
        if (active) {
          document.documentElement.classList.add(RESIZING_CLASS);
        } else {
          document.documentElement.classList.remove(RESIZING_CLASS);
        }
      },
    });
    resizeTrackerRef.current = tracker;
    const onStorage = (event: StorageEvent) => {
      if (event.key !== null && event.key !== STORAGE_KEY) return;
      externalSeenRef.current = true;
      queueMicrotask(() => {
        externalSeenRef.current = false;
      });
      tracker.onStorageValue(event.newValue ?? readSettingsText(), performance.now());
    };
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener("storage", onStorage);
      tracker.dispose();
      resizeTrackerRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!externalSeenRef.current) {
      resizeTrackerRef.current?.syncLocal(settings);
    }
  }, [settings]);

  useEffect(() => () => queueRef.current?.dispose(), []);

  const onTaskbar = useIslandOnTaskbar();
  const glassHidden = taskbarHidesGlass({ placed: onTaskbar.placed, look: settings.taskbarLook, mode });
  const marginY = islandMarginY(settings);
  const glassEnabled = settings.appearanceMode === "liquidGlass";
  const nativeGlassBackdrop = isMacOS && glassEnabled ? settings.glassBackdrop : undefined;
  const nativeGlassActive = nativeGlassBackdrop === "native";
  const nativeGlassIntensity = nativeGlassActive ? settings.glassIntensity : undefined;
  const nativeGlassTint = nativeGlassActive ? (backgroundColor ?? settings.islandBackgroundColor) : undefined;
  const nativeTopFilletRadius = nativeGlassActive ? settings.topFilletRadius : undefined;

  useEffect(() => {
    if (!ready || !queueRef.current) return;
    const nativeMode: islandApi.NativeIslandMode = mode === "collapsed" && previewOpen ? "preview" : mode;
    const synced = queueRef.current.schedule({
      mode: nativeMode,
      settings,
      expandedHeight: expandedIslandHeight,
      expandedWidth: expandedIslandWidth,
      widestWidth: widestIslandWidth,
      collapsedWidth: collapsedIslandWidth,
      collapsedHeight: collapsedIslandHeight,
      previewWidth,
      previewHeight,
      notchRingExtra,
      isTucked,
      isDimmed,
      gamePassthrough,
      hideTuckStrip,
      indicatorSlim,
      glassHidden,
      backgroundColor,
    });
    if (!didShowInitialWindow.current) {
      void Promise.race([synced, wait(SYNC_WAIT_BEFORE_SHOW_MS)]).finally(() => {
        void showReadyIsland();
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    ready,
    expandedIslandHeight,
    expandedIslandWidth,
    widestIslandWidth,
    collapsedIslandWidth,
    collapsedIslandHeight,
    previewOpen,
    previewWidth,
    previewHeight,
    notchRingExtra,
    isTucked,
    isDimmed,
    gamePassthrough,
    hideTuckStrip,
    indicatorSlim,
    glassHidden,
    mode,
    marginY,
    glassEnabled,
    nativeGlassBackdrop,
    nativeGlassIntensity,
    nativeGlassTint,
    nativeTopFilletRadius,
    settings.collapsedScale,
    settings.expandedScale,
    settings.islandCornerRadius,
    settings.islandCornerShape,
    settings.islandMonitor,
    settings.tuckStyle,
    settings.tuckLipHeight,
    settings.tuckLipWidth,
    settings.islandMotionSpeed,
    settings.hoverHaptic,
    settings.hoverHapticStrength,
    reducedMotion,
    interactionRetry,
    showReadyIsland,
  ]);

  useClickFocus(mode === "expanded");
  useCollapseOnBlur(mode === "expanded" && collapseOnBlur, onCollapse, onTaskbar.placed);

  return { isPositionDetached, nativeGlassState, minimizeIsland, startIslandDrag, resetIslandPosition };
}
