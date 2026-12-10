import type { TranslatorEngineInfo } from "@fuyu/plugin-services";
import {
  DEFAULT_PROVIDER_MODELS,
  TRANSLATION_PROVIDERS,
  isBuiltinTranslationProvider,
  isLoopbackCustomBaseUrl,
  type BuiltinTranslationProvider,
  type TranslationProvider,
} from "./providers.ts";
import {
  imageModelKey,
  parseImageModelKey,
  type TranslationSettings,
} from "./storage.ts";

export type PurposeOption = {
  value: string;
  label: string;
};

function configuredBuiltinSet(engines: readonly TranslatorEngineInfo[], customBaseUrl: string): Set<BuiltinTranslationProvider> {
  const ready = new Set<BuiltinTranslationProvider>();
  for (const item of engines) {
    if (isBuiltinTranslationProvider(item.engine) && item.hasSecret === true) {
      ready.add(item.engine);
    }
  }
  if (isLoopbackCustomBaseUrl(customBaseUrl)) {
    ready.add("custom");
  }
  return ready;
}

export function buildPurposeProviderOptions({
  engines,
  customBaseUrl,
  current,
  allowPluginEngines,
  providerLabel,
}: {
  engines: readonly TranslatorEngineInfo[];
  customBaseUrl: string;
  current?: TranslationProvider;
  allowPluginEngines: boolean;
  providerLabel: (provider: TranslationProvider) => string;
}): PurposeOption[] {
  const readyBuiltins = configuredBuiltinSet(engines, customBaseUrl);
  const options: PurposeOption[] = [];
  const seen = new Set<string>();
  for (const id of TRANSLATION_PROVIDERS) {
    if (!readyBuiltins.has(id)) continue;
    seen.add(id);
    options.push({ value: id, label: providerLabel(id) });
  }
  if (allowPluginEngines) {
    for (const item of engines) {
      if (isBuiltinTranslationProvider(item.engine) || item.hasSecret === false || seen.has(item.engine)) continue;
      seen.add(item.engine);
      options.push({ value: item.engine, label: providerLabel(item.engine) });
    }
  }
  if (current && !seen.has(current)) {
    options.push({ value: current, label: providerLabel(current) });
  }
  return options;
}

export function buildVisionModelOptions({
  settings,
  engines,
  providerLabel,
  defaultModelFor,
}: {
  settings: TranslationSettings;
  engines: readonly TranslatorEngineInfo[];
  providerLabel: (provider: TranslationProvider) => string;
  defaultModelFor?: (provider: BuiltinTranslationProvider) => string | undefined;
}): PurposeOption[] {
  const readyBuiltins = configuredBuiltinSet(engines, settings.customBaseUrl);
  const options: PurposeOption[] = [];
  const seen = new Set<string>();
  const format = (provider: BuiltinTranslationProvider, model: string) => {
    const trimmed = model.trim();
    const resolved = trimmed || defaultModelFor?.(provider) || DEFAULT_PROVIDER_MODELS[provider] || "";
    const name = providerLabel(provider);
    return resolved ? `${name} · ${resolved}` : name;
  };
  for (const entry of settings.imageModels) {
    const parsed = parseImageModelKey(entry);
    if (!parsed || !isBuiltinTranslationProvider(parsed.provider)) continue;
    if (!readyBuiltins.has(parsed.provider)) continue;
    const key = imageModelKey(parsed.provider, parsed.model);
    if (seen.has(key)) continue;
    seen.add(key);
    options.push({ value: key, label: format(parsed.provider, parsed.model) });
  }
  const current = settings.overrides.vision;
  if (current && isBuiltinTranslationProvider(current.provider)) {
    const key = imageModelKey(current.provider, current.model);
    if (!seen.has(key)) {
      options.push({ value: key, label: format(current.provider, current.model) });
    }
  }
  return options;
}
