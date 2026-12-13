import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import {
  APPEARANCE_MODES,
  ISLAND_FORMS,
  JELLYFISH_STYLES,
  MASCOT_MOODS,
  RESOLVED_THEMES,
  THEME_MODES,
} from "@fuyu/plugin-services";

export const APPEARANCE_FILE = "appearance.json";
export const ISLAND_WINDOW = "island";
export const SOURCE_SYMBOL = Symbol.for("fuyu.plugin-source");
export const MAX_PLUGIN_MOOD_PRIORITY = 40;
export const DEFAULT_PLUGIN_MOOD_PRIORITY = 30;
export const MAX_MOOD_TTL_MS = 10 * 60 * 1000;
export const BUILTIN_THEMES = Object.freeze([
  Object.freeze({ id: "fuyu.dark", name: Object.freeze({ "zh-CN": "深色默认", en: "Dark Default" }), plugin: null, builtin: true }),
  Object.freeze({ id: "fuyu.light", name: Object.freeze({ "zh-CN": "浅色默认", en: "Light Default" }), plugin: null, builtin: true }),
  Object.freeze({ id: "fuyu.liquid-glass", name: Object.freeze({ "zh-CN": "液态玻璃", en: "Liquid Glass" }), plugin: null, builtin: true }),
]);

export const DEFAULT_APPEARANCE = Object.freeze({
  jellyfishStyle: "vector",
  themeMode: "dark",
  resolvedTheme: "dark",
  accentColor: null,
  appearanceMode: "classic",
  islandForm: "auto",
  at: 0,
});

function appearanceError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function appearanceFile(dataDir) {
  return join(dataDir, APPEARANCE_FILE);
}

function normalizeAccentColor(value, fallback = null) {
  if (value === undefined) return fallback;
  if (value === null || value === "") return null;
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  return trimmed.length > 0 && trimmed.length <= 32 ? trimmed : fallback;
}

export function normalizeAppearance(value) {
  const style = value?.jellyfishStyle;
  if (!JELLYFISH_STYLES.includes(style)) return DEFAULT_APPEARANCE;
  const themeMode = THEME_MODES.includes(value?.themeMode) ? value.themeMode : DEFAULT_APPEARANCE.themeMode;
  const resolvedTheme = RESOLVED_THEMES.includes(value?.resolvedTheme)
    ? value.resolvedTheme
    : themeMode === "light"
      ? "light"
      : DEFAULT_APPEARANCE.resolvedTheme;
  const appearanceMode = APPEARANCE_MODES.includes(value?.appearanceMode) ? value.appearanceMode : DEFAULT_APPEARANCE.appearanceMode;
  const islandForm = ISLAND_FORMS.includes(value?.islandForm) ? value.islandForm : DEFAULT_APPEARANCE.islandForm;
  const accentColor = normalizeAccentColor(value?.accentColor, DEFAULT_APPEARANCE.accentColor);
  const at = value?.at;
  return {
    jellyfishStyle: style,
    themeMode,
    resolvedTheme,
    accentColor,
    appearanceMode,
    islandForm,
    at: typeof at === "number" && Number.isFinite(at) && at > 0 ? at : 0,
  };
}

export function readAppearance(file) {
  try {
    return normalizeAppearance(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export function writeAppearance(file, appearance) {
  const temp = `${file}.tmp`;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(temp, `${JSON.stringify(appearance)}\n`);
  renameSync(temp, file);
}

export function appearanceEquals(a, b) {
  return (
    a.jellyfishStyle === b.jellyfishStyle &&
    a.themeMode === b.themeMode &&
    a.resolvedTheme === b.resolvedTheme &&
    a.accentColor === b.accentColor &&
    a.appearanceMode === b.appearanceMode &&
    a.islandForm === b.islandForm
  );
}

export function reportedAppearance(current, params, caller, now) {
  if (caller?.window !== ISLAND_WINDOW || caller.plugin !== undefined) {
    throw appearanceError("forbidden", "appearance/v1 report only answers Fuyu's island window");
  }
  const base = normalizeAppearance(current);
  const style = params?.jellyfishStyle;
  if (!JELLYFISH_STYLES.includes(style)) {
    throw appearanceError("bad-params", `appearance/v1 report needs jellyfishStyle, one of ${JELLYFISH_STYLES.join(", ")}`);
  }
  if (params.themeMode !== undefined && !THEME_MODES.includes(params.themeMode)) {
    throw appearanceError("bad-params", `appearance/v1 report themeMode must be one of ${THEME_MODES.join(", ")}`);
  }
  if (params.resolvedTheme !== undefined && !RESOLVED_THEMES.includes(params.resolvedTheme)) {
    throw appearanceError("bad-params", `appearance/v1 report resolvedTheme must be one of ${RESOLVED_THEMES.join(", ")}`);
  }
  if (params.appearanceMode !== undefined && !APPEARANCE_MODES.includes(params.appearanceMode)) {
    throw appearanceError("bad-params", `appearance/v1 report appearanceMode must be one of ${APPEARANCE_MODES.join(", ")}`);
  }
  if (params.islandForm !== undefined && !ISLAND_FORMS.includes(params.islandForm)) {
    throw appearanceError("bad-params", `appearance/v1 report islandForm must be one of ${ISLAND_FORMS.join(", ")}`);
  }
  if (params.accentColor !== undefined && params.accentColor !== null && typeof params.accentColor !== "string") {
    throw appearanceError("bad-params", "appearance/v1 report accentColor must be a string or null");
  }
  const themeMode = params.themeMode ?? base.themeMode;
  const resolvedTheme = params.resolvedTheme ?? (params.themeMode === "light" ? "light" : params.themeMode === "dark" ? "dark" : base.resolvedTheme);
  const next = {
    jellyfishStyle: style,
    themeMode,
    resolvedTheme,
    accentColor: normalizeAccentColor(params.accentColor, base.accentColor),
    appearanceMode: params.appearanceMode ?? base.appearanceMode,
    islandForm: params.islandForm ?? base.islandForm,
    at: now,
  };
  return appearanceEquals(base, next) && base.at > 0 ? current : next;
}

export function sanitizeMood(value) {
  return typeof value === "string" && MASCOT_MOODS.includes(value) ? value : "idle";
}

export function parseMoodSubmission(params, caller, now) {
  if (!params || typeof params !== "object" || Array.isArray(params)) {
    throw appearanceError("bad-params", "appearance/v1 setMood expects an object with mood");
  }
  const isAppWindow = Boolean(caller?.window && !caller.plugin);
  const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!plugin && !isAppWindow) {
    throw appearanceError("forbidden", "appearance/v1 setMood requires a plugin or app window caller");
  }
  const source = typeof params.source === "string" && params.source.trim() !== ""
    ? params.source.trim().slice(0, 64)
    : plugin ?? "app";
  const rawPriority = typeof params.priority === "number" && Number.isFinite(params.priority) ? Math.round(params.priority) : DEFAULT_PLUGIN_MOOD_PRIORITY;
  const priority = isAppWindow
    ? Math.max(0, Math.min(100, rawPriority))
    : Math.max(0, Math.min(MAX_PLUGIN_MOOD_PRIORITY, rawPriority));
  let expiresAt = null;
  if (params.expiresInMs !== undefined && params.expiresInMs !== null) {
    if (typeof params.expiresInMs !== "number" || !Number.isFinite(params.expiresInMs) || params.expiresInMs <= 0) {
      throw appearanceError("bad-params", "appearance/v1 setMood expiresInMs must be a positive number");
    }
    expiresAt = now + Math.min(MAX_MOOD_TTL_MS, Math.round(params.expiresInMs));
  }
  const id = plugin ? `plugin:${plugin}:${source}` : `app:${source}`;
  return {
    id,
    plugin,
    source,
    mood: sanitizeMood(params.mood),
    priority,
    updatedAt: now,
    expiresAt,
  };
}

export function collectPluginThemes(entries) {
  const list = [...BUILTIN_THEMES];
  const seen = new Set(list.map((item) => item.id));
  if (!entries) return list;
  for (const entry of entries) {
    if (entry?.options?.disabled === true) continue;
    const meta = entry?.options?.[SOURCE_SYMBOL];
    const themes = meta?.declared?.themes;
    const pluginId = meta?.package ?? entry?.options?.id ?? null;
    if (!pluginId || !Array.isArray(themes)) continue;
    for (const theme of themes) {
      if (!theme || typeof theme.id !== "string") continue;
      const qualifiedId = `${pluginId}:${theme.id}`;
      if (seen.has(qualifiedId)) continue;
      seen.add(qualifiedId);
      list.push({
        id: qualifiedId,
        name: theme.name,
        ...(theme.description !== undefined ? { description: theme.description } : {}),
        plugin: pluginId,
        builtin: false,
      });
    }
  }
  return list;
}
