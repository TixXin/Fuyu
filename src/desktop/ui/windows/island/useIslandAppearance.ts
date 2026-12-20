import { useMemo } from "react";
import type { IslandContributedStyle, IslandGlow } from "../../features/plugin-kernel/islandContributions";
import { notchRingExtra, notchRingLook } from "../../lib/settings/notchRingSettings";
import type { IslandSettings } from "../../lib/settings/types";
import { surfaceThemeColors } from "../../lib/theme/themeMode";
import { useAccentColor } from "../../lib/theme/useAccentColor";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { isLightIsland } from "../../utils/color";
import type { IslandEdge, IslandNotch } from "./api";
import { notchLook } from "./notch";
import { useNotchRimView } from "./notch-rim/useNotchRimView";
import { ringLit } from "./notch-ring/ringPlan";
import type { SpaceSweep } from "./notch-ring/sweepPlan";
import { useNotchRingView } from "./notch-ring/useNotchRingView";
import { composeIslandStageStyle, resolveSurfaceTint } from "./stageStyle";
import type { IslandMode } from "./types";
import { useDevicePixelRatio } from "./useDevicePixelRatio";
import { useIslandGlass } from "./useIslandGlass";
import type { IslandOnTaskbar } from "./useIslandOnTaskbar";
import type { IslandSide } from "./useIslandSide";
import { useTaskbarParts } from "./useTaskbarParts";

export function useIslandAppearance(params: {
  settings: IslandSettings;
  mode: IslandMode;
  notch: IslandNotch | null;
  side: IslandSide | null;
  edge: IslandEdge | null;
  onTaskbar: IslandOnTaskbar;
  isTucked: boolean;
  quiet: boolean;
  spaceSweep: SpaceSweep | null;
  contributedGlow: IslandGlow | null;
  style: IslandContributedStyle;
  collapsedIslandWidth: number;
  collapsedIslandHeight: number;
  expandedIslandHeight: number;
  expandedIslandWidth: number;
  fullTopStrip: boolean;
  islandOpacity: number;
  popupDragHeight: number | null;
}) {
  const {
    settings,
    mode,
    notch,
    side,
    edge,
    onTaskbar,
    isTucked,
    quiet,
    spaceSweep,
    contributedGlow,
    style,
    collapsedIslandWidth,
    collapsedIslandHeight,
    expandedIslandHeight,
    expandedIslandWidth,
    fullTopStrip,
    islandOpacity,
    popupDragHeight,
  } = params;
  const look = useMemo(
    () => (mode !== "collapsed" ? surfaceThemeColors(settings, "panel") : notch ? notchLook(settings) : surfaceThemeColors(settings, "collapsed")),
    [mode, notch, settings],
  );
  const accent = useAccentColor(settings);
  const notchRim = useNotchRimView(settings, accent, quiet);
  const notchRing = useNotchRingView(settings, accent, quiet, spaceSweep);
  const ringExtra = notch && !notch.simulated && mode === "collapsed" && !isTucked
    ? notchRingExtra(settings, ringLit(notchRingLook(settings, "Island"), contributedGlow), settings.collapsedScale)
    : 0;
  const devicePixelRatio = useDevicePixelRatio();
  const reducedMotion = useReducedMotion();
  const fadeEdge = onTaskbar.placed ? "bottom" : edge;
  const taskbarParts = useTaskbarParts({
    onTaskbar,
    settings,
    look,
    mode,
    docked: side === null && notch === null,
    accent,
    devicePixelRatio,
    collapsedIslandWidth,
    expandedIslandHeight,
    expandedIslandWidth,
    edge: fadeEdge,
  });
  const { taskbarClear, lightStage } = taskbarParts;
  const surfaceTint = useMemo(
    () => resolveSurfaceTint(style, look, lightStage || isLightIsland(look.islandBackgroundColor)),
    [style, look, lightStage],
  );
  const { glass, glassStyle, layerState } = useIslandGlass({
    settings,
    background: surfaceTint ? surfaceTint.backgroundHex : look.islandBackgroundColor,
    accent,
    cover: surfaceTint ? surfaceTint.glassCover : style.tint,
    mode,
    isTucked,
    quiet,
    reducedMotion,
  });
  const stageStyle = useMemo(
    () =>
      composeIslandStageStyle({
        look,
        settings,
        mode,
        collapsedIslandWidth,
        collapsedIslandHeight,
        expandedIslandHeight,
        expandedIslandWidth,
        accent,
        devicePixelRatio,
        fadeEdge,
        reducedMotion,
        fullTopStrip,
        ringExtra,
        islandOpacity,
        popupDragHeight,
        styleVars: style.vars,
        glassStyle,
        surfaceTint,
      }),
    [collapsedIslandWidth, collapsedIslandHeight, fullTopStrip, ringExtra, expandedIslandHeight, expandedIslandWidth, popupDragHeight, mode, look, settings, accent, devicePixelRatio, fadeEdge, reducedMotion, islandOpacity, style.vars, glassStyle, surfaceTint],
  );

  return { look, accent, notchRim, notchRing, ringExtra, taskbarParts, taskbarClear, lightStage, surfaceTint, glass, layerState, stageStyle };
}
