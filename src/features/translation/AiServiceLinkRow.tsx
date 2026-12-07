import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import type { TranslationSettings } from "../../lib/ai-services/storage";
import { useTranslatorEngines } from "./useTranslatorEngines";

export function AiServiceLinkRow({ settings, onOpen }: { settings: TranslationSettings; onOpen: () => void }) {
  const text = useTranslation().settings.translation;
  const { hasSecret, providerLabel, defaultModel } = useTranslatorEngines(settings.provider, true, 0, settings.customBaseUrl);
  const model = settings.models[settings.provider]?.trim() || defaultModel || "";
  return (
    <SettingsRow
      title={text.aiLink}
      description={hasSecret ? text.aiLinkUsing(providerLabel, model) : text.aiLinkNotSet}
      control={<SettingsLinkButton onClick={onOpen}>{text.aiLinkOpen}</SettingsLinkButton>}
    />
  );
}
