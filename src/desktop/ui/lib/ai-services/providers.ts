import { createEngineRegistry, type CustomTranslationEngineSpec } from "../../utils/aiEngines.mjs";

export const TRANSLATION_PROVIDERS = [
  "deepseek",
  "volcengine",
  "dashscope",
  "moonshot",
  "siliconflow",
  "openai",
  "custom",
] as const;

export type BuiltinTranslationProvider = (typeof TRANSLATION_PROVIDERS)[number];
export type TranslationProvider = BuiltinTranslationProvider | (string & {});

export const DEFAULT_TRANSLATION_PROVIDER: BuiltinTranslationProvider = "siliconflow";
export const LEGACY_TRANSLATION_PROVIDER: BuiltinTranslationProvider = "deepseek";

export const DEFAULT_PROVIDER_MODELS: Partial<Record<BuiltinTranslationProvider, string>> = {
  deepseek: "deepseek-flash",
};

export const translationEngines = createEngineRegistry();
export const registerTranslationEngine = (spec: CustomTranslationEngineSpec) => translationEngines.register(spec);
export const subscribeTranslationEngines = (listener: () => void) => translationEngines.subscribe(listener);

export function isBuiltinTranslationProvider(value: unknown): value is BuiltinTranslationProvider {
  return TRANSLATION_PROVIDERS.includes(value as BuiltinTranslationProvider);
}

export function isTranslationProvider(value: unknown): value is TranslationProvider {
  return isBuiltinTranslationProvider(value) || translationEngines.has(value);
}

const MAX_CUSTOM_BASE_URL_LENGTH = 500;

export function isLoopbackCustomBaseUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > MAX_CUSTOM_BASE_URL_LENGTH) return false;
  try {
    const url = new URL(trimmed);
    if (url.username || url.password || url.search || url.hash) return false;
    if (url.protocol !== "http:" && url.protocol !== "https:") return false;
    return url.hostname === "localhost" || url.hostname === "127.0.0.1" || url.hostname === "[::1]" || url.hostname === "::1";
  } catch {
    return false;
  }
}

export type { CustomTranslationEngineSpec };
