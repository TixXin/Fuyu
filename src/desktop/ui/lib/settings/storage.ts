import type { Translations } from "../../i18n";
import { carriedJellyfishStyle, createPresetId, DEFAULT_SETTINGS, getDefaultSettingPresets, mergeWithDefaultSettingPresets, normalizeSettings } from "./settings.ts";
import { ISLAND_SETTINGS_KEY } from "./installState.ts";
import { NOTCH_FLASH_MIGRATION_KEY } from "./collapsedText.ts";
import { registerSettingTidying } from "../settings-backup/settingTidying.ts";
import { readString, writeString } from "../storage.ts";
import type { IslandPreset, IslandSettings } from "./types";

export const STORAGE_KEY = ISLAND_SETTINGS_KEY;
export const SETTINGS_UPDATED_EVENT = "fuyu-settings-updated";
export const COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY =
  "fuyu-collapsed-text-default-v1";
export const GLASS_BACKDROP_DEFAULT_MIGRATION_KEY =
  "fuyu-glass-backdrop-default-v1";
export const AGENT_LIGHT_JELLYFISH_MIGRATION_KEY =
  "fuyu-agent-light-jellyfish-v1";
export const PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY =
  "fuyu-panel-fade-floor-default-v1";
export const SETTINGS_PRESETS_STORAGE_KEY = "fuyu-setting-presets";

registerSettingTidying(STORAGE_KEY, (stored) => (stored === undefined ? DEFAULT_SETTINGS : normalizeSettings(stored as Partial<IslandSettings>)));

const ONE_TIME_MIGRATIONS: {
  key: string;
  apply: (settings: IslandSettings) => IslandSettings;
}[] = [
  {
    key: COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY,
    apply: (settings) => ({ ...settings, showCollapsedText: true }),
  },
  {
    key: GLASS_BACKDROP_DEFAULT_MIGRATION_KEY,
    apply: (settings) =>
      settings.glassBackdrop === "wallpaper"
        ? { ...settings, glassBackdrop: "native" }
        : settings,
  },
  {
    key: AGENT_LIGHT_JELLYFISH_MIGRATION_KEY,
    apply: (settings) =>
      settings.agentLightStyle === "dot"
        ? { ...settings, agentLightStyle: "mark" }
        : settings,
  },
  {
    key: PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY,
    apply: (settings) =>
      settings.panelFadeFloor === 86
        ? { ...settings, panelFadeFloor: 100 }
        : settings,
  },
];

function markMigrated(keys: string[]) {
  for (const key of keys) window.localStorage.setItem(key, "1");
}

export function skipOneTimeMigrations() {
  markMigrated([...ONE_TIME_MIGRATIONS.map(({ key }) => key), NOTCH_FLASH_MIGRATION_KEY]);
}

export function loadSettings(): IslandSettings {
  const stored = window.localStorage.getItem(STORAGE_KEY);

  if (!stored) {
    markMigrated(ONE_TIME_MIGRATIONS.map(({ key }) => key));
    return DEFAULT_SETTINGS;
  }

  try {
    const parsed = JSON.parse(stored) as Partial<IslandSettings> & {
      margin?: number;
    };
    const normalized = normalizeSettings(parsed);
    const pending = ONE_TIME_MIGRATIONS.filter(
      ({ key }) => window.localStorage.getItem(key) !== "1",
    );

    if (pending.length === 0) return normalized;

    const migrated = pending.reduce(
      (settings, { apply }) => apply(settings),
      normalized,
    );
    if (migrated !== normalized) {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(migrated));
    }
    markMigrated(pending.map(({ key }) => key));
    return migrated;
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function loadSettingPresets(t: Translations): IslandPreset[] {
  const stored = window.localStorage.getItem(SETTINGS_PRESETS_STORAGE_KEY);

  if (!stored) {
    return getDefaultSettingPresets();
  }

  try {
    const parsed = JSON.parse(stored) as Partial<IslandPreset>[];

    if (!Array.isArray(parsed)) {
      return getDefaultSettingPresets();
    }

    const presets = parsed
      .filter((preset): preset is Partial<IslandPreset> => typeof preset === "object" && preset !== null)
      .map((preset, index) => ({
        id:
          typeof preset.id === "string" && preset.id
            ? preset.id
            : createPresetId(),
        name:
          typeof preset.name === "string" && preset.name.trim()
            ? preset.name.trim()
            : t.settings.presets.defaultName(index + 1),
        settings: normalizeSettings(preset.settings),
        ...carriedJellyfishStyle(preset.jellyfishStyle),
        createdAt:
          typeof preset.createdAt === "number" ? preset.createdAt : Date.now(),
        isDefault: false,
      }));

    const loaded = mergeWithDefaultSettingPresets(presets);
    const withoutId = (preset: Partial<IslandPreset>) => typeof preset === "object" && preset !== null && (typeof preset.id !== "string" || !preset.id);
    if (parsed.some(withoutId)) writeString(SETTINGS_PRESETS_STORAGE_KEY, JSON.stringify(loaded));
    return loaded;
  } catch {
    return getDefaultSettingPresets();
  }
}

export function readSettingsText() {
  return readString(STORAGE_KEY);
}

export function saveSettings(settings: IslandSettings) {
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  if (typeof window.dispatchEvent === "function" && typeof Event === "function") {
    window.dispatchEvent(new Event(SETTINGS_UPDATED_EVENT));
  }
}

export function saveSettingPresets(presets: IslandPreset[]) {
  window.localStorage.setItem(
    SETTINGS_PRESETS_STORAGE_KEY,
    JSON.stringify(presets),
  );
}
