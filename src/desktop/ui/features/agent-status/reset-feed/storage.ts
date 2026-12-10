import { readJson, writeJson } from "../../../lib/storage.ts";
import type { ResetProvider } from "./api";

export const OFFICIAL_RESET_STORAGE_KEY = "fuyu-official-reset-feed";
export const OFFICIAL_RESET_SETTINGS_EVENT = "fuyu-official-reset-settings-changed";

export const OFFICIAL_RESET_PROVIDERS: readonly ResetProvider[] = ["codex", "antigravity", "claude"];
export const OFFICIAL_RESET_INTERVALS = [5, 15, 30, 60] as const;

export type OfficialResetEventFlags = {
  completed: boolean;
  scheduled: boolean;
  banked: boolean;
};

export type OfficialResetSettings = {
  enabled: boolean;
  providers: Record<ResetProvider, boolean>;
  events: OfficialResetEventFlags;
  intervalMinutes: number;
  pushImmediately: boolean;
  codexOfficialUsage: boolean;
};

export const DEFAULT_OFFICIAL_RESET_SETTINGS: OfficialResetSettings = {
  enabled: false,
  providers: { codex: true, antigravity: true, claude: true },
  events: { completed: true, scheduled: true, banked: true },
  intervalMinutes: 15,
  pushImmediately: true,
  codexOfficialUsage: false,
};

export function normalizeOfficialResetSettings(value: unknown): OfficialResetSettings {
  const fallback = DEFAULT_OFFICIAL_RESET_SETTINGS;
  if (!value || typeof value !== "object") return fallback;
  const raw = value as Record<string, unknown>;
  const rawProviders = raw.providers && typeof raw.providers === "object" ? (raw.providers as Record<string, unknown>) : {};
  const rawEvents = raw.events && typeof raw.events === "object" ? (raw.events as Record<string, unknown>) : {};
  const bool = (input: unknown, otherwise: boolean) => (typeof input === "boolean" ? input : otherwise);
  return {
    enabled: bool(raw.enabled, fallback.enabled),
    providers: Object.fromEntries(
      OFFICIAL_RESET_PROVIDERS.map((provider) => [provider, bool(rawProviders[provider], fallback.providers[provider])]),
    ) as Record<ResetProvider, boolean>,
    events: {
      completed: bool(rawEvents.completed, fallback.events.completed),
      scheduled: bool(rawEvents.scheduled, fallback.events.scheduled),
      banked: bool(rawEvents.banked, fallback.events.banked),
    },
    intervalMinutes: (OFFICIAL_RESET_INTERVALS as readonly unknown[]).includes(raw.intervalMinutes)
      ? (raw.intervalMinutes as number)
      : fallback.intervalMinutes,
    pushImmediately: bool(raw.pushImmediately, fallback.pushImmediately),
    codexOfficialUsage: bool(raw.codexOfficialUsage, fallback.codexOfficialUsage),
  };
}

export function loadOfficialResetSettings(): OfficialResetSettings {
  return normalizeOfficialResetSettings(readJson(OFFICIAL_RESET_STORAGE_KEY));
}

export function saveOfficialResetSettings(settings: OfficialResetSettings) {
  writeJson(OFFICIAL_RESET_STORAGE_KEY, settings);
}
