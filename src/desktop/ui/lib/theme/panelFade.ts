import { HEX_COLOR_PATTERN } from "../../utils/color.ts";
import { clamp } from "../../utils/number.ts";
import {
  MAX_PANEL_FADE_END,
  MAX_PANEL_FADE_FLOOR,
  MAX_PANEL_FADE_START,
  MIN_PANEL_FADE_FLOOR,
  MIN_PANEL_FADE_SPAN,
  MIN_PANEL_FADE_START,
  type PanelFadeCurve,
  type PanelFadeDirection,
  type PanelFadeSettingValues,
} from "../settings/panelFadeSettings.ts";
import type { AppearanceMode } from "../settings/types";

export type PanelFadeTarget = "expanded" | "collapsed" | "sideDock";
export type PanelFadeEdge = "top" | "bottom" | "left" | "right" | null | undefined;

export type PanelFadeInput = {
  settings: PanelFadeSettingValues;
  backgroundColor: string;
  opacity: number;
  appearanceMode: AppearanceMode;
  isLight: boolean;
  edge?: PanelFadeEdge;
  target?: PanelFadeTarget;
};

const CURVE_STEPS = 6;

export function shouldApplyPanelFade(
  settings: Pick<PanelFadeSettingValues, "panelFade" | "panelFadeScope">,
  target: PanelFadeTarget,
): boolean {
  if (!settings.panelFade) return false;
  if (target === "expanded") return true;
  if (target === "collapsed") return settings.panelFadeScope === "expandedAndCollapsed" || settings.panelFadeScope === "all";
  return settings.panelFadeScope === "all";
}

export function resolvePanelFadeDirection(direction: PanelFadeDirection, edge?: PanelFadeEdge): "down" | "up" {
  if (direction === "down" || direction === "up") return direction;
  return edge === "bottom" ? "up" : "down";
}

export function samplePanelFadeCurve(curve: PanelFadeCurve, t: number): number {
  const x = clamp(t, 0, 1);
  if (curve === "linear") return x;
  if (curve === "easeIn") return x * x;
  if (curve === "easeOut") return 1 - (1 - x) * (1 - x);
  return x * x * (3 - 2 * x);
}

function parseHexRgb(hex: string): [number, number, number] {
  const clean = HEX_COLOR_PATTERN.test(hex) ? hex.slice(1) : "000000";
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

function roundDecimal(value: number, digits: number) {
  const factor = 10 ** digits;
  return Math.round(value * factor) / factor;
}

export function buildPanelFade(input: PanelFadeInput): string {
  const { settings, backgroundColor, opacity, appearanceMode, isLight, edge } = input;
  const target = input.target ?? "expanded";
  if (!shouldApplyPanelFade(settings, target)) return "";

  const start = clamp(Math.round(settings.panelFadeStart), MIN_PANEL_FADE_START, MAX_PANEL_FADE_START);
  const end = clamp(Math.round(settings.panelFadeEnd), start + MIN_PANEL_FADE_SPAN, MAX_PANEL_FADE_END);
  const baseAlpha = clamp(opacity, 0, 100) / 100;
  const floorPct = appearanceMode === "liquidGlass" ? settings.panelFadeFloorGlass : settings.panelFadeFloor;
  const floorAlpha = baseAlpha * (clamp(floorPct, MIN_PANEL_FADE_FLOOR, MAX_PANEL_FADE_FLOOR) / 100);

  const baseHex = HEX_COLOR_PATTERN.test(backgroundColor) ? backgroundColor : "#000000";
  const customTint = isLight ? settings.panelFadeTintColorLight : settings.panelFadeTintColor;
  const tintHex = settings.panelFadeTint === "custom" && HEX_COLOR_PATTERN.test(customTint) ? customTint : baseHex;
  const [r0, g0, b0] = parseHexRgb(baseHex);
  const [r1, g1, b1] = parseHexRgb(tintHex);

  const colorAt = (progress: number) => {
    const r = Math.round(r0 + (r1 - r0) * progress);
    const g = Math.round(g0 + (g1 - g0) * progress);
    const b = Math.round(b0 + (b1 - b0) * progress);
    const a = roundDecimal(baseAlpha + (floorAlpha - baseAlpha) * progress, 3);
    return `rgba(${r}, ${g}, ${b}, ${a})`;
  };

  const steps = settings.panelFadeCurve === "linear" ? 1 : CURVE_STEPS;
  const stops: string[] = [];
  if (start > 0) stops.push(`${colorAt(0)} 0%`);
  for (let i = 0; i <= steps; i += 1) {
    const t = i / steps;
    const pos = roundDecimal(start + (end - start) * t, 1);
    const progress = samplePanelFadeCurve(settings.panelFadeCurve, t);
    stops.push(`${colorAt(progress)} ${pos}%`);
  }
  if (end < 100) stops.push(`${colorAt(1)} 100%`);

  const direction = resolvePanelFadeDirection(settings.panelFadeDirection, edge) === "up" ? "to top" : "to bottom";
  return `linear-gradient(${direction}, ${stops.join(", ")})`;
}
