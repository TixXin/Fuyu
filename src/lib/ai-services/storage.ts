import {
  DEFAULT_TRANSLATION_PROVIDER,
  LEGACY_TRANSLATION_PROVIDER,
  isTranslationProvider,
  type TranslationProvider,
} from "./providers.ts";

export type Direction = "auto" | "zh-en" | "en-zh";
export type ReasoningEffort = "default" | "none" | "low" | "medium" | "high";
export type ReasoningEffortParam = Exclude<ReasoningEffort, "default">;
export const REASONING_EFFORTS: readonly ReasoningEffort[] = ["default", "none", "low", "medium", "high"];
export type TranslationSettings = {
  shortcut: string;
  selectionShortcut: string;
  direction: Direction;
  provider: TranslationProvider;
  customBaseUrl: string;
  models: Partial<Record<TranslationProvider, string>>;
  pasteClipboardOnOpen: boolean;
  autoTranslate: boolean;
  imageModels: string[];
  reasoningEfforts: Record<string, ReasoningEffortParam>;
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
  imageModels: [],
  reasoningEfforts: {},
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

export function imageModelKey(provider: string, model: string | null | undefined): string {
  return `${provider}:${model?.trim() ?? ""}`;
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

export function normalizeTranslationSettings(stored: unknown): TranslationSettings {
  if (typeof stored !== "object" || stored === null) return DEFAULT_SETTINGS;
  const value = stored as Record<string, unknown>;
  const provider = isTranslationProvider(value.provider) ? value.provider : LEGACY_TRANSLATION_PROVIDER;
  const models = normalizeModels(value.models);
  return {
    shortcut: normalizeShortcut(value.shortcut, DEFAULT_SETTINGS.shortcut, LEGACY_DEFAULT_SHORTCUTS),
    direction: value.direction === "zh-en" || value.direction === "en-zh" ? value.direction : "auto",
    provider,
    customBaseUrl: typeof value.customBaseUrl === "string" ? value.customBaseUrl : "",
    models,
    selectionShortcut: normalizeShortcut(value.selectionShortcut, DEFAULT_SELECTION_SHORTCUT),
    pasteClipboardOnOpen: value.pasteClipboardOnOpen !== false,
    autoTranslate: value.autoTranslate === true,
    imageModels: normalizeImageModels(value.imageModels),
    reasoningEfforts: normalizeReasoningEfforts(value, provider, models),
  };
}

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
