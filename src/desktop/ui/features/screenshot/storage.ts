import { registerSettingTidying } from "../../lib/settings-backup/settingTidying.ts";
import { readJson, writeJson } from "../../lib/storage.ts";
import { ANNOTATION_COLORS, FILLS, RECENT_COLORS, STROKE_LEVELS, isHexColor, type AnnotationStyle, type Fill, type StrokeLevel } from "./annotations.ts";
import { normalizeScreenshotSettings, type ScreenshotSettings } from "./settings.ts";

export const ANNOTATION_STYLE_KEY = "fuyu-screenshot-annotation";

export const DEFAULT_ANNOTATION_STYLE: AnnotationStyle = { color: ANNOTATION_COLORS[0], level: 1, fill: "none", box: false, recent: [] };

export function normalizeAnnotationStyle(value: unknown): AnnotationStyle {
  const saved = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const color = isHexColor(saved.color) ? saved.color.toUpperCase() : DEFAULT_ANNOTATION_STYLE.color;
  const level = (STROKE_LEVELS as readonly unknown[]).includes(saved.level) ? (saved.level as StrokeLevel) : DEFAULT_ANNOTATION_STYLE.level;
  const fill = (FILLS as readonly unknown[]).includes(saved.fill) ? (saved.fill as Fill) : DEFAULT_ANNOTATION_STYLE.fill;
  const box = saved.box === true;
  const recent = Array.isArray(saved.recent) ? [...new Set(saved.recent.filter(isHexColor).map((item) => item.toUpperCase()))].slice(0, RECENT_COLORS) : [];
  return { color, level, fill, box, recent };
}

export function loadAnnotationStyle(): AnnotationStyle {
  return normalizeAnnotationStyle(readJson(ANNOTATION_STYLE_KEY));
}

export function saveAnnotationStyle(style: AnnotationStyle) {
  writeJson(ANNOTATION_STYLE_KEY, style);
}

export const SCREENSHOT_SETTINGS_KEY = "fuyu-screenshot-settings";

registerSettingTidying(SCREENSHOT_SETTINGS_KEY, normalizeScreenshotSettings);

export function loadScreenshotSettings(): ScreenshotSettings {
  return normalizeScreenshotSettings(readJson(SCREENSHOT_SETTINGS_KEY));
}

export function saveScreenshotSettings(settings: ScreenshotSettings) {
  writeJson(SCREENSHOT_SETTINGS_KEY, settings);
}
