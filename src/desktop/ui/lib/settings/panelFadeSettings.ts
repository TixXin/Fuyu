import { clamp } from "../../utils/number.ts";
import { getColorSetting } from "../../utils/color.ts";
import { oneOf } from "./settingsLimits.ts";

export const PANEL_FADE_CURVES = ["linear", "easeIn", "easeOut", "smooth"] as const;
export const PANEL_FADE_DIRECTIONS = ["auto", "down", "up"] as const;
export const PANEL_FADE_TINTS = ["follow", "custom"] as const;
export const PANEL_FADE_SCOPES = ["expanded", "expandedAndCollapsed", "all"] as const;
export const PANEL_FADE_PRESETS = ["subtle", "medium", "airy"] as const;

export type PanelFadeCurve = (typeof PANEL_FADE_CURVES)[number];
export type PanelFadeDirection = (typeof PANEL_FADE_DIRECTIONS)[number];
export type PanelFadeTint = (typeof PANEL_FADE_TINTS)[number];
export type PanelFadeScope = (typeof PANEL_FADE_SCOPES)[number];
export type PanelFadePresetId = (typeof PANEL_FADE_PRESETS)[number];

export const MIN_PANEL_FADE_START = 0;
export const MAX_PANEL_FADE_START = 90;
export const MIN_PANEL_FADE_SPAN = 5;
export const MAX_PANEL_FADE_END = 100;
export const MIN_PANEL_FADE_FLOOR = 0;
export const MAX_PANEL_FADE_FLOOR = 100;

export type PanelFadeSettingValues = {
  panelFade: boolean;
  panelFadeStart: number;
  panelFadeEnd: number;
  panelFadeFloor: number;
  panelFadeFloorGlass: number;
  panelFadeCurve: PanelFadeCurve;
  panelFadeDirection: PanelFadeDirection;
  panelFadeTint: PanelFadeTint;
  panelFadeTintColor: string;
  panelFadeTintColorLight: string;
  panelFadeScope: PanelFadeScope;
};

export type PanelFadePresetValues = Pick<
  PanelFadeSettingValues,
  "panelFadeStart" | "panelFadeEnd" | "panelFadeFloor" | "panelFadeFloorGlass" | "panelFadeCurve"
>;

export const PANEL_FADE_PRESET_VALUES: Record<PanelFadePresetId, PanelFadePresetValues> = {
  subtle: {
    panelFadeStart: 60,
    panelFadeEnd: 100,
    panelFadeFloor: 100,
    panelFadeFloorGlass: 70,
    panelFadeCurve: "smooth",
  },
  medium: {
    panelFadeStart: 45,
    panelFadeEnd: 96,
    panelFadeFloor: 100,
    panelFadeFloorGlass: 40,
    panelFadeCurve: "smooth",
  },
  airy: {
    panelFadeStart: 35,
    panelFadeEnd: 90,
    panelFadeFloor: 80,
    panelFadeFloorGlass: 15,
    panelFadeCurve: "easeOut",
  },
};

export const PANEL_FADE_SETTING_KEYS = [
  "panelFade",
  "panelFadeStart",
  "panelFadeEnd",
  "panelFadeFloor",
  "panelFadeFloorGlass",
  "panelFadeCurve",
  "panelFadeDirection",
  "panelFadeTint",
  "panelFadeTintColor",
  "panelFadeTintColorLight",
  "panelFadeScope",
] as const satisfies readonly (keyof PanelFadeSettingValues)[];

export const DEFAULT_PANEL_FADE_SETTINGS: PanelFadeSettingValues = {
  panelFade: false,
  ...PANEL_FADE_PRESET_VALUES.medium,
  panelFadeDirection: "auto",
  panelFadeTint: "follow",
  panelFadeTintColor: "#181b23",
  panelFadeTintColorLight: "#f5f8ff",
  panelFadeScope: "expanded",
};

export const ONYX_PANEL_FADE_SETTINGS: PanelFadeSettingValues = {
  ...DEFAULT_PANEL_FADE_SETTINGS,
  panelFade: true,
  panelFadeTint: "custom",
};

export function panelFadePresetOf(settings: PanelFadePresetValues): PanelFadePresetId | "custom" {
  for (const id of PANEL_FADE_PRESETS) {
    const preset = PANEL_FADE_PRESET_VALUES[id];
    if (
      settings.panelFadeStart === preset.panelFadeStart &&
      settings.panelFadeEnd === preset.panelFadeEnd &&
      settings.panelFadeFloor === preset.panelFadeFloor &&
      settings.panelFadeFloorGlass === preset.panelFadeFloorGlass &&
      settings.panelFadeCurve === preset.panelFadeCurve
    ) {
      return id;
    }
  }
  return "custom";
}

function intInRange(value: unknown, min: number, max: number, fallback: number) {
  return typeof value === "number" && Number.isFinite(value) ? clamp(Math.round(value), min, max) : fallback;
}

export function normalizePanelFadeSettings(
  saved: Partial<Record<keyof PanelFadeSettingValues | "uiSkin", unknown>> | null | undefined,
): PanelFadeSettingValues {
  const legacyOnyx = saved?.uiSkin === "onyx" && saved.panelFade === undefined;
  const base = legacyOnyx ? ONYX_PANEL_FADE_SETTINGS : DEFAULT_PANEL_FADE_SETTINGS;
  const panelFadeStart = intInRange(saved?.panelFadeStart, MIN_PANEL_FADE_START, MAX_PANEL_FADE_START, base.panelFadeStart);
  const rawEnd = intInRange(saved?.panelFadeEnd, MIN_PANEL_FADE_START + MIN_PANEL_FADE_SPAN, MAX_PANEL_FADE_END, base.panelFadeEnd);
  const panelFadeEnd = clamp(rawEnd, panelFadeStart + MIN_PANEL_FADE_SPAN, MAX_PANEL_FADE_END);
  return {
    panelFade: typeof saved?.panelFade === "boolean" ? saved.panelFade : base.panelFade,
    panelFadeStart,
    panelFadeEnd,
    panelFadeFloor: intInRange(saved?.panelFadeFloor, MIN_PANEL_FADE_FLOOR, MAX_PANEL_FADE_FLOOR, base.panelFadeFloor),
    panelFadeFloorGlass: intInRange(saved?.panelFadeFloorGlass, MIN_PANEL_FADE_FLOOR, MAX_PANEL_FADE_FLOOR, base.panelFadeFloorGlass),
    panelFadeCurve: oneOf(PANEL_FADE_CURVES, saved?.panelFadeCurve, base.panelFadeCurve),
    panelFadeDirection: oneOf(PANEL_FADE_DIRECTIONS, saved?.panelFadeDirection, base.panelFadeDirection),
    panelFadeTint: oneOf(PANEL_FADE_TINTS, saved?.panelFadeTint, base.panelFadeTint),
    panelFadeTintColor: getColorSetting(saved?.panelFadeTintColor, base.panelFadeTintColor),
    panelFadeTintColorLight: getColorSetting(saved?.panelFadeTintColorLight, base.panelFadeTintColorLight),
    panelFadeScope: oneOf(PANEL_FADE_SCOPES, saved?.panelFadeScope, base.panelFadeScope),
  };
}
