import type { Dispatch, SetStateAction, ReactNode } from "react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { AiServiceLinkRow } from "./AiServiceLinkRow";
import type { TranslationSettings } from "../../lib/ai-services/storage";

export function TranslationSettingsSection({ settings, setSettings, lead, useFooter, onOpenAiServices }: {
  lead?: ReactNode;
  useFooter?: ReactNode;
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
  onOpenAiServices: () => void;
}) {
  const t = useTranslation();
  return (
    <SettingsGroup title={t.settings.translation.behaviorTitle} footer={useFooter}>
      {lead}
      <SettingsToggleRow title={t.settings.translation.pasteOnOpen} hint={t.settings.translation.pasteOnOpenHint} checked={settings.pasteClipboardOnOpen} onChange={(pasteClipboardOnOpen) => setSettings((current) => ({ ...current, pasteClipboardOnOpen }))} />
      <SettingsToggleRow title={t.settings.translation.autoTranslate} hint={t.settings.translation.autoTranslateHint} checked={settings.autoTranslate} onChange={(autoTranslate) => setSettings((current) => ({ ...current, autoTranslate }))} />
      <SettingsToggleRow title={t.settings.translation.keepOpenWithContent} hint={t.settings.translation.keepOpenWithContentHint} checked={settings.keepOpenWithContent} onChange={(keepOpenWithContent) => setSettings((current) => ({ ...current, keepOpenWithContent }))} />
      <AiServiceLinkRow settings={settings} onOpen={onOpenAiServices} />
    </SettingsGroup>
  );
}
