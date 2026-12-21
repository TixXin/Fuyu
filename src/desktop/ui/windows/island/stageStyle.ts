import type { CSSProperties } from "react";
import { computeSafeIslandTint, type SafeIslandTintResult } from "../../features/plugin-kernel/islandSurfaceTint";
import type { IslandContributedStyle } from "../../features/plugin-kernel/islandContributions";
import { hexToRgba } from "../../lib/settings/settings";
import { COLLAPSED_HEIGHT_PX } from "../../lib/settings/settingsLimits";
import type { IslandSettings } from "../../lib/settings/types";
import { islandMotionVariables } from "../../lib/theme/islandMotion";
import { buildPanelFade } from "../../lib/theme/panelFade";
import { accentVariables, inkVariables } from "../../lib/theme/themeMode";
import { isLightIsland } from "../../utils/color";
import type { IslandEdge } from "./api";
import { drawnCornerShape } from "./islandOutline";
import { COLLAPSED_ISLAND_HEIGHT } from "./layout";
import type { IslandMode } from "./types";

export function getIslandStageStyle(
  settings: IslandSettings,
  mode: IslandMode,
  collapsedIslandWidth: number,
  expandedIslandHeight: number,
  expandedIslandWidth: number,
  accent: string | null = null,
  devicePixelRatio = window.devicePixelRatio,
  edge: IslandEdge | null = null,
) {
  const glassStrength = settings.glassIntensity / 100;
  const glassMaskOpacity = settings.opacity / 100;
  const panelFade = buildPanelFade({
    settings,
    backgroundColor: settings.islandBackgroundColor,
    opacity: settings.opacity,
    appearanceMode: settings.appearanceMode,
    isLight: isLightIsland(settings.islandBackgroundColor),
    edge,
    target: mode,
  });
  const fadeVariables: Partial<Record<"--island-panel-fade" | "--island-panel-solid", string>> = panelFade
    ? { "--island-panel-fade": panelFade, "--island-panel-solid": "var(--island-fill)" }
    : settings.panelFade ? { "--island-panel-fade": "initial" } : {};

  return ({
    "--island-fill": hexToRgba(settings.islandBackgroundColor, settings.opacity / 100),
    ...fadeVariables,
    "--island-scale": mode === "collapsed" ? settings.collapsedScale : settings.expandedScale,
    "--island-collapsed-scale": settings.collapsedScale,
    "--island-expanded-scale": settings.expandedScale,
    "--collapsed-island-width": `${collapsedIslandWidth}px`,
    "--expanded-island-height": `${expandedIslandHeight}px`,
    "--expanded-island-width": `${expandedIslandWidth}px`,
    "--island-top-fillet-size": settings.topFilletRadius,
    "--island-device-pixel": `${1 / devicePixelRatio}px`,
    "--island-pixel-nudge": Number.isInteger(devicePixelRatio) ? "0px" : "0.001px",
    "--island-corner-radius-size": settings.islandCornerRadius,
    "--island-corner-shape": settings.islandCornerShape,
    "--island-corner-k": drawnCornerShape(settings.islandCornerShape) === "squircle" ? 0.9192 : 0.5523,
    "--task-text-color": settings.taskTextColor,
    "--island-pulse-color": settings.pulseColor,
    "--island-pulse-glow-color": hexToRgba(settings.pulseColor, 0.72),
    ...accentVariables(accent),
    "--island-pulse-brightness": `${settings.pulseBrightness}%`,
    "--island-background-color": settings.islandBackgroundColor,
    ...inkVariables(settings),
    "--glass-intensity": glassStrength,
    "--glass-mask-opacity": glassMaskOpacity,
    "--glass-soft-alpha": 0.045 + glassStrength * 0.045,
    "--glass-shadow-alpha": 0.14 + glassStrength * 0.1,
    "--glass-inset-alpha": 0.2 + glassStrength * 0.2,
    "--glass-cyan-alpha": glassStrength * 0.16,
    "--glass-magenta-alpha": glassStrength * 0.1,
    "--glass-glow-alpha": 0.16 + glassStrength * 0.14,
    "--glass-accent-alpha": glassStrength * 0.055,
    "--glass-refraction-opacity": 0.45 + glassStrength * 0.38,
    "--glass-border-alpha": 0.1 + glassStrength * 0.18,
    "--glass-inner-accent-alpha": glassStrength * 0.08,
    "--glass-highlight-opacity": 0.34 + glassStrength * 0.38,
    "--glass-panel-accent-alpha": glassStrength * 0.085,
    "--glass-panel-blur": `${10 + glassStrength * 9}px`,
    "--glass-tint-color": hexToRgba(
      settings.islandBackgroundColor,
      glassMaskOpacity,
    ),
    "--glass-collapsed-tint-color": hexToRgba(
      settings.islandBackgroundColor,
      glassMaskOpacity,
    ),
  }) as CSSProperties;
}

export function resolveSurfaceTint(
  style: Pick<IslandContributedStyle, "tint" | "tintStrength" | "tintSource">,
  look: Pick<IslandSettings, "islandBackgroundColor" | "opacity" | "appearanceMode"> &
    Partial<Pick<IslandSettings, "taskTextColor" | "islandMotion" | "noticePulse">>,
  isLight: boolean,
): SafeIslandTintResult | null {
  if (!style.tint || style.tintSource !== "surface") return null;
  if (look.islandMotion === "none" || look.noticePulse === false) return null;
  return computeSafeIslandTint({
    color: style.tint,
    strength: style.tintStrength,
    baseBackground: look.islandBackgroundColor,
    opacity: look.opacity,
    isLight,
    appearanceMode: look.appearanceMode,
    primaryInk: look.taskTextColor,
  });
}

export function composeIslandStageStyle(params: {
  look: IslandSettings;
  settings: IslandSettings;
  mode: IslandMode;
  collapsedIslandWidth: number;
  collapsedIslandHeight: number;
  expandedIslandHeight: number;
  expandedIslandWidth: number;
  accent: string | null;
  devicePixelRatio: number;
  fadeEdge: IslandEdge | null;
  reducedMotion: boolean;
  fullTopStrip: boolean;
  ringExtra: number;
  islandOpacity: number;
  popupDragHeight: number | null;
  styleVars: Readonly<Record<string, string>>;
  glassStyle: CSSProperties;
  surfaceTint: SafeIslandTintResult | null;
}): CSSProperties {
  const {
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
    styleVars,
    glassStyle,
    surfaceTint,
  } = params;
  return {
    ...getIslandStageStyle(look, mode, collapsedIslandWidth, expandedIslandHeight, expandedIslandWidth, accent, devicePixelRatio, fadeEdge),
    ...islandMotionVariables(settings.islandMotion, mode === "collapsed" ? "close" : "open", reducedMotion, settings.islandBounce, settings.islandMotionSpeed),
    ...(collapsedIslandHeight !== COLLAPSED_ISLAND_HEIGHT ? { "--collapsed-island-height": `${collapsedIslandHeight}px` } : {}),
    ...(fullTopStrip && mode === "collapsed" ? { "--island-top-fillet-size": 0 } : {}),
    ...(ringExtra > 0 ? { "--island-notch-ring-extra": `${ringExtra}px` } : {}),
    ...(islandOpacity < 1 ? { "--island-opacity": String(islandOpacity) } : {}),
    ...(settings.islandMotion === "none" ? { "--island-opacity-duration": "0ms" } : {}),
    ...(popupDragHeight !== null ? { "--notice-drag-height": `${popupDragHeight}px` } : {}),
    ...styleVars,
    ...glassStyle,
    ...(surfaceTint ? surfaceTint.vars : {}),
  } as CSSProperties;
}

export const COLLAPSED_HEIGHT_FALLBACK = COLLAPSED_HEIGHT_PX;
