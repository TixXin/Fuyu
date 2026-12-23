import {
  DEFAULT_TRANSLATION_PROVIDER,
  LEGACY_TRANSLATION_PROVIDER,
  isBuiltinTranslationProvider,
  isTranslationProvider,
  type TranslationProvider,
} from "./providers.ts";
import {
  normalizeCustomProfiles,
  normalizeDisabledProviders,
  type CustomAiProfile,
} from "./profiles.ts";
import { normalizeDirection, type Direction } from "./languages.ts";
import { registerSettingTidying } from "../settings-backup/settingTidying.ts";

export type { Direction };
export type ReasoningEffort = "default" | "none" | "low" | "medium" | "high";
export type ReasoningEffortParam = Exclude<ReasoningEffort, "default">;
export const REASONING_EFFORTS: readonly ReasoningEffort[] = ["default", "none", "low", "medium", "high"];
export type AiPurpose = "translate" | "ask" | "vision";
export const AI_PURPOSES: readonly AiPurpose[] = ["translate", "ask", "vision"];
export type AiServiceOverride = {
  provider: TranslationProvider;
  model: string;
};
export type AiServiceOverrides = Partial<Record<AiPurpose, AiServiceOverride>>;
export type TranslationSettings = {
  shortcut: string;
  selectionShortcut: string;
  direction: Direction;
  provider: TranslationProvider;
  customBaseUrl: string;
  models: Partial<Record<TranslationProvider, string>>;
  pasteClipboardOnOpen: boolean;
  autoTranslate: boolean;
  keepOpenWithContent: boolean;
  imageModels: string[];
  reasoningEfforts: Record<string, ReasoningEffortParam>;
  overrides: AiServiceOverrides;
  customProfiles: CustomAiProfile[];
  activeCustomProfileId: string | null;
  disabledProviders: TranslationProvider[];
};
export const STORAGE_KEY = "fuyu-translation-settings";
const LEGACY_DEFAULT_SHORTCUTS = new Set(["Alt+Space", "Alt+C"]);
const DEFAULT_SELECTION_SHORTCUT = "Ctrl+Alt+T";

export const DEFAULT_SETTINGS: TranslationSettings = {
  shortcut: "Ctrl+Shift+F",
  selectionShortcut: DEFAULT_SELECTION_SHORTCUT,
  direction: "auto",
  provider: DEFAULT_TRANSLATION_PROVIDER,
  customBaseUrl: "",
  models: {},
  pasteClipboardOnOpen: true,
  autoTranslate: false,
  keepOpenWithContent: false,
  imageModels: [],
  reasoningEfforts: {},
  overrides: {},
  customProfiles: [],
  activeCustomProfileId: null,
  disabledProviders: [],
};

function normalizeModels(value: unknown): TranslationSettings["models"] {
  if (typeof value !== "object" || value === null) return {};
  return Object.fromEntries(
    Object.entries(value).filter(
      (entry): entry is [TranslationProvider, string] =>
        isTranslationProvider(entry[0]) && typeof entry[1] === "string",
    ),
  );
}

const MAX_IMAGE_MODELS = 64;
const MAX_IMAGE_MODEL_KEY = 300;
const MAX_OVERRIDE_PROVIDER = 100;

export function imageModelKey(provider: string, model: string | null | undefined): string {
  return `${provider}:${model?.trim() ?? ""}`;
}

export function parseImageModelKey(key: string): { provider: string; model: string } | null {
  const colon = key.indexOf(":");
  if (colon <= 0) return null;
  return { provider: key.slice(0, colon), model: key.slice(colon + 1) };
}

export function canSeeImages(settings: TranslationSettings, provider: string, model: string | null | undefined): boolean {
  return settings.imageModels.includes(imageModelKey(provider, model));
}

export function withImageModel(settings: TranslationSettings, provider: string, model: string | null | undefined, images: boolean): TranslationSettings {
  const key = imageModelKey(provider, model);
  const rest = settings.imageModels.filter((entry) => entry !== key);
  return { ...settings, imageModels: images ? [...rest, key].slice(-MAX_IMAGE_MODELS) : rest };
}

function normalizeImageModels(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const keys = value.filter((entry): entry is string => typeof entry === "string" && entry.includes(":") && entry.length <= MAX_IMAGE_MODEL_KEY);
  return [...new Set(keys)].slice(-MAX_IMAGE_MODELS);
}

function normalizeShortcut(value: unknown, fallback: string, legacyDefaults?: ReadonlySet<string>): string {
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  if (!trimmed) return "";
  return legacyDefaults?.has(trimmed) ? fallback : trimmed;
}

export function isReasoningEffort(value: unknown): value is ReasoningEffort {
  return typeof value === "string" && REASONING_EFFORTS.includes(value as ReasoningEffort);
}

export function reasoningEffortParam(effort: ReasoningEffort): ReasoningEffortParam | null {
  return effort === "default" ? null : effort;
}

export function reasoningEffortOf(settings: TranslationSettings, provider: string, model: string | null | undefined): ReasoningEffort {
  return settings.reasoningEfforts[imageModelKey(provider, model)] ?? "default";
}

export function reasoningEffortFor(settings: TranslationSettings, provider: string, model: string | null | undefined): ReasoningEffortParam | null {
  return reasoningEffortParam(reasoningEffortOf(settings, provider, model));
}

export function withReasoningEffort(settings: TranslationSettings, provider: string, model: string | null | undefined, effort: ReasoningEffort): TranslationSettings {
  const key = imageModelKey(provider, model);
  const rest = Object.entries(settings.reasoningEfforts).filter(([entry]) => entry !== key);
  const next = effort === "default" ? rest : [...rest, [key, effort] as const].slice(-MAX_IMAGE_MODELS);
  return { ...settings, reasoningEfforts: Object.fromEntries(next) };
}

function normalizeReasoningEfforts(value: Record<string, unknown>, provider: TranslationProvider, models: TranslationSettings["models"]): TranslationSettings["reasoningEfforts"] {
  const stored = value.reasoningEfforts;
  if (typeof stored !== "object" || stored === null || Array.isArray(stored)) {
    const legacy = value.reasoningEffort;
    return isReasoningEffort(legacy) && legacy !== "default" ? { [imageModelKey(provider, models[provider])]: legacy } : {};
  }
  const entries = Object.entries(stored).filter((entry): entry is [string, ReasoningEffortParam] =>
    entry[0].includes(":") && entry[0].length <= MAX_IMAGE_MODEL_KEY && isReasoningEffort(entry[1]) && entry[1] !== "default");
  return Object.fromEntries(entries.slice(-MAX_IMAGE_MODELS));
}

function normalizeOverrides(value: unknown): AiServiceOverrides {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return {};
  const record = value as Record<string, unknown>;
  const result: AiServiceOverrides = {};
  for (const purpose of AI_PURPOSES) {
    const raw = record[purpose];
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) continue;
    const entry = raw as Record<string, unknown>;
    const provider = typeof entry.provider === "string" ? entry.provider.trim() : "";
    if (!provider || provider.length > MAX_OVERRIDE_PROVIDER) continue;
    if (purpose !== "translate" && !isBuiltinTranslationProvider(provider)) continue;
    const model = typeof entry.model === "string" ? entry.model.trim().slice(0, MAX_IMAGE_MODEL_KEY) : "";
    result[purpose] = { provider: provider as TranslationProvider, model };
  }
  return result;
}

export function resolvePurposeEngine(
  settings: TranslationSettings,
  purpose: AiPurpose,
): { provider: TranslationProvider; model: string | null } {
  const override = settings.overrides[purpose];
  if (override) {
    const model = override.model.trim() || settings.models[override.provider]?.trim() || null;
    return { provider: override.provider, model };
  }
  return { provider: settings.provider, model: settings.models[settings.provider]?.trim() || null };
}

export function withPurposeOverride(
  settings: TranslationSettings,
  purpose: AiPurpose,
  override: AiServiceOverride | null,
): TranslationSettings {
  if (override === null) {
    const rest = { ...settings.overrides };
    delete rest[purpose];
    return { ...settings, overrides: rest };
  }
  return {
    ...settings,
    overrides: {
      ...settings.overrides,
      [purpose]: { provider: override.provider, model: override.model },
    },
  };
}

export function purposeEngineChoice(
  settings: TranslationSettings,
  purpose: AiPurpose,
): { engine: TranslationProvider; model: string | null } | undefined {
  if (settings.overrides[purpose]) {
    const chosen = resolvePurposeEngine(settings, purpose);
    return { engine: chosen.provider, model: chosen.model };
  }
  if (purpose === "vision" && settings.overrides.ask) {
    return { engine: settings.provider, model: settings.models[settings.provider]?.trim() || null };
  }
  return undefined;
}

export function normalizeTranslationSettings(stored: unknown): TranslationSettings {
  if (typeof stored !== "object" || stored === null) return DEFAULT_SETTINGS;
  const value = stored as Record<string, unknown>;
  const provider = isTranslationProvider(value.provider) ? value.provider : LEGACY_TRANSLATION_PROVIDER;
  const models = normalizeModels(value.models);
  const customProfiles = normalizeCustomProfiles(value.customProfiles);
  const rawActiveId = typeof value.activeCustomProfileId === "string" ? value.activeCustomProfileId.trim() : "";
  const activeCustomProfileId =
    rawActiveId && customProfiles.some((item) => item.id === rawActiveId && item.enabled) ? rawActiveId : null;
  return {
    shortcut: normalizeShortcut(value.shortcut, DEFAULT_SETTINGS.shortcut, LEGACY_DEFAULT_SHORTCUTS),
    direction: normalizeDirection(value.direction),
    provider,
    customBaseUrl: typeof value.customBaseUrl === "string" ? value.customBaseUrl : "",
    models,
    selectionShortcut: normalizeShortcut(value.selectionShortcut, DEFAULT_SELECTION_SHORTCUT),
    pasteClipboardOnOpen: value.pasteClipboardOnOpen !== false,
    autoTranslate: value.autoTranslate === true,
    keepOpenWithContent: value.keepOpenWithContent === true,
    imageModels: normalizeImageModels(value.imageModels),
    reasoningEfforts: normalizeReasoningEfforts(value, provider, models),
    overrides: normalizeOverrides(value.overrides),
    customProfiles,
    activeCustomProfileId,
    disabledProviders: normalizeDisabledProviders(value.disabledProviders, provider),
  };
}

registerSettingTidying(STORAGE_KEY, normalizeTranslationSettings);

export function loadSettings(): TranslationSettings {
  try {
    return normalizeTranslationSettings(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null"));
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function saveTranslationSettings(settings: TranslationSettings) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
}
