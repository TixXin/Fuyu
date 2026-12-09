import type { Dispatch, SetStateAction } from "react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useLocale, useTranslation } from "../../i18n";
import {
  DEFAULT_PROVIDER_MODELS,
  isBuiltinTranslationProvider,
  translationEngines,
  type BuiltinTranslationProvider,
  type TranslationProvider,
} from "../../lib/ai-services/providers";
import { buildPurposeProviderOptions, buildVisionModelOptions } from "../../lib/ai-services/purposeOptions";
import {
  imageModelKey,
  parseImageModelKey,
  withPurposeOverride,
  type AiPurpose,
  type TranslationSettings,
} from "../../lib/ai-services/storage";
import { useTranslatorEngines } from "./useTranslatorEngines";

const FOLLOW_DEFAULT = "";

export function AiPurposeOverridesGroup({
  settings,
  setSettings,
  secretRevision = 0,
}: {
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
  secretRevision?: number;
}) {
  const t = useTranslation();
  const { locale } = useLocale();
  const text = t.settings.translation;
  const { engines } = useTranslatorEngines(settings.provider, true, secretRevision, settings.customBaseUrl);

  const labelFor = (provider: TranslationProvider) => {
    if (isBuiltinTranslationProvider(provider)) return t.translator.providers[provider];
    const matched = engines.find((item) => item.engine === provider);
    const local = translationEngines.get(provider);
    return matched?.label?.[locale] ?? local?.label?.[locale] ?? provider;
  };

  const defaultModelFor = (provider: TranslationProvider): string | null => {
    const saved = settings.models[provider]?.trim();
    if (saved) return saved;
    if (isBuiltinTranslationProvider(provider)) return DEFAULT_PROVIDER_MODELS[provider] ?? null;
    const matched = engines.find((item) => item.engine === provider);
    return matched?.defaultModel ?? translationEngines.get(provider)?.defaultModel ?? null;
  };

  const translateOverride = settings.overrides.translate;
  const askOverride = settings.overrides.ask;
  const visionOverride = settings.overrides.vision;

  const translateOptions = [
    { value: FOLLOW_DEFAULT, label: text.overrideFollowDefault },
    ...buildPurposeProviderOptions({
      engines,
      customBaseUrl: settings.customBaseUrl,
      current: translateOverride?.provider,
      allowPluginEngines: true,
      providerLabel: labelFor,
    }),
  ];

  const askOptions = [
    { value: FOLLOW_DEFAULT, label: text.overrideFollowDefault },
    ...buildPurposeProviderOptions({
      engines,
      customBaseUrl: settings.customBaseUrl,
      current: askOverride?.provider,
      allowPluginEngines: false,
      providerLabel: labelFor,
    }),
  ];

  const visionCandidates = buildVisionModelOptions({
    settings,
    engines,
    providerLabel: labelFor,
    defaultModelFor: (provider: BuiltinTranslationProvider) => DEFAULT_PROVIDER_MODELS[provider],
  });
  const visionOptions = [
    { value: FOLLOW_DEFAULT, label: text.overrideFollowDefault },
    ...visionCandidates,
  ];
  const visionValue = visionOverride ? imageModelKey(visionOverride.provider, visionOverride.model) : FOLLOW_DEFAULT;

  const pickProvider = (purpose: Exclude<AiPurpose, "vision">, next: string) => {
    if (!next) {
      setSettings((current) => withPurposeOverride(current, purpose, null));
      return;
    }
    const provider = next as TranslationProvider;
    setSettings((current) => withPurposeOverride(current, purpose, {
      provider,
      model: current.models[provider]?.trim() ?? "",
    }));
  };

  const setModel = (purpose: Exclude<AiPurpose, "vision">, provider: TranslationProvider, model: string) => {
    setSettings((current) => withPurposeOverride(current, purpose, { provider, model }));
  };

  const pickVision = (next: string) => {
    if (!next) {
      setSettings((current) => withPurposeOverride(current, "vision", null));
      return;
    }
    const parsed = parseImageModelKey(next);
    if (!parsed) return;
    setSettings((current) => withPurposeOverride(current, "vision", {
      provider: parsed.provider as TranslationProvider,
      model: parsed.model,
    }));
  };

  return (
    <SettingsGroup title={text.overridesTitle} footer={<SettingsFootnote text={text.overridesFooter} />}>
      <SettingsRow
        title={text.overrideTranslate}
        hint={text.overrideTranslateHint}
        control={
          <SettingsSelect
            value={translateOverride?.provider ?? FOLLOW_DEFAULT}
            options={translateOptions}
            ariaLabel={text.overrideTranslate}
            onChange={(next) => pickProvider("translate", next)}
          />
        }
      />
      {translateOverride && (
        <SettingsRow indent searchable={false} title={text.overrideModel}>
          <SettingsInput
            monospace
            autoComplete="off"
            aria-label={`${text.overrideTranslate} ${text.overrideModel}`}
            value={translateOverride.model}
            placeholder={text.overrideModelPlaceholder(defaultModelFor(translateOverride.provider))}
            onChange={(event) => setModel("translate", translateOverride.provider, event.currentTarget.value)}
          />
        </SettingsRow>
      )}
      <SettingsRow
        title={text.overrideAsk}
        hint={text.overrideAskHint}
        control={
          <SettingsSelect
            value={askOverride?.provider ?? FOLLOW_DEFAULT}
            options={askOptions}
            ariaLabel={text.overrideAsk}
            onChange={(next) => pickProvider("ask", next)}
          />
        }
      />
      {askOverride && (
        <SettingsRow indent searchable={false} title={text.overrideModel}>
          <SettingsInput
            monospace
            autoComplete="off"
            aria-label={`${text.overrideAsk} ${text.overrideModel}`}
            value={askOverride.model}
            placeholder={text.overrideModelPlaceholder(defaultModelFor(askOverride.provider))}
            onChange={(event) => setModel("ask", askOverride.provider, event.currentTarget.value)}
          />
        </SettingsRow>
      )}
      <SettingsRow
        title={text.overrideVision}
        hint={text.overrideVisionHint}
        description={visionCandidates.length === 0 ? text.overrideVisionEmpty : undefined}
        control={
          <SettingsSelect
            value={visionValue}
            options={visionOptions}
            ariaLabel={text.overrideVision}
            onChange={pickVision}
          />
        }
      />
    </SettingsGroup>
  );
}
