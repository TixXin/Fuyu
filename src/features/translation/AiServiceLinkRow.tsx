import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { resolvePurposeEngine, type TranslationSettings } from "../../lib/ai-services/storage";
import { useTranslationEngineStatus } from "./useTranslationEngineStatus";

export function AiServiceLinkRow({ settings, onOpen }: { settings: TranslationSettings; onOpen: () => void }) {
  const text = useTranslation().settings.translation;
  const effective = resolvePurposeEngine(settings, "translate");
  const { hasSecret, providerLabel, defaultModel } = useTranslationEngineStatus(effective.provider, true, settings.customBaseUrl);
  const model = effective.model || defaultModel || "";
  return (
    <SettingsRow
      title={text.aiLink}
      description={hasSecret ? text.aiLinkUsing(providerLabel, model) : text.aiLinkNotSet}
      control={<SettingsLinkButton onClick={onOpen}>{text.aiLinkOpen}</SettingsLinkButton>}
    />
  );
}
