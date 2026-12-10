import { translatorV1, type TranslatorEngineInfo } from "@fuyu/plugin-services";
import { useEffect, useState } from "react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { unwrapTranslatorError } from "../../utils/aiErrors.mjs";
import {
  DEFAULT_PROVIDER_MODELS,
  isBuiltinTranslationProvider,
  isLoopbackCustomBaseUrl,
  subscribeTranslationEngines,
  translationEngines,
  type BuiltinTranslationProvider,
  type TranslationProvider,
} from "../../lib/ai-services/providers";

const translator = windowServices.get(translatorV1);

export function useTranslationEngineStatus(provider: TranslationProvider, active = true, customBaseUrl?: string) {
  const t = useTranslation();
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [engines, setEngines] = useState<readonly TranslatorEngineInfo[]>([]);
  const [engineSecret, setEngineSecret] = useState(() => !isBuiltinTranslationProvider(provider) && translationEngines.has(provider));
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);

  useEffect(() => {
    const bump = () => setRevision((value) => value + 1);
    const offChanged = translator.on("changed", bump);
    const offLocal = subscribeTranslationEngines(bump);
    const offWatch = windowServices.watch(bump);
    return () => {
      void offChanged();
      offLocal();
      offWatch();
    };
  }, []);

  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    void translator.engines()
      .then((result) => {
        if (cancelled) return;
        const list = Array.isArray(result?.engines) ? result.engines : [];
        setEngines(list);
        const match = list.find((item) => item.engine === provider);
        setEngineSecret(match ? match.hasSecret === true : !isBuiltinTranslationProvider(provider));
        setError("");
      })
      .catch((failure: unknown) => {
        if (!cancelled) setError(errorText(unwrapTranslatorError(failure)));
      });
    return () => {
      cancelled = true;
    };
  }, [active, provider, revision, errorText]);

  const hasSecret = provider === "custom" && customBaseUrl !== undefined
    ? engineSecret || isLoopbackCustomBaseUrl(customBaseUrl)
    : engineSecret;
  const matched = engines.find((item) => item.engine === provider);
  const localCustom = translationEngines.get(provider);
  const builtin = isBuiltinTranslationProvider(provider);
  const providerLabel = builtin
    ? t.translator.providers[provider as BuiltinTranslationProvider]
    : matched?.label?.[locale] ?? localCustom?.label?.[locale] ?? provider;
  const defaultModel = builtin
    ? DEFAULT_PROVIDER_MODELS[provider as BuiltinTranslationProvider]
    : matched?.defaultModel ?? localCustom?.defaultModel;

  return { hasSecret, error, providerLabel, defaultModel };
}
