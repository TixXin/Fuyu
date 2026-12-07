import type { Dispatch, SetStateAction, ReactNode } from "react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { AiPluginRow } from "./AiPluginRow";
import { AiServiceGroup } from "./AiServiceGroup";
import type { TranslationSettings } from "./storage";
import { isMacOS } from "../../lib/platform";

export function TranslationSettingsSection({ settings, setSettings, lead, useFooter }: {
  lead?: ReactNode;
  useFooter?: ReactNode;
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
}) {
  const t = useTranslation();
  return (
    <>
      <SettingsGroup title={t.settings.translation.behaviorTitle} footer={useFooter}>
        {lead}
        <SettingsToggleRow title={t.settings.translation.pasteOnOpen} description={t.settings.translation.pasteOnOpenHint} checked={settings.pasteClipboardOnOpen} onChange={(pasteClipboardOnOpen) => setSettings((current) => ({ ...current, pasteClipboardOnOpen }))} />
        <SettingsToggleRow title={t.settings.translation.autoTranslate} description={t.settings.translation.autoTranslateHint} checked={settings.autoTranslate} onChange={(autoTranslate) => setSettings((current) => ({ ...current, autoTranslate }))} />
      </SettingsGroup>
      <AiServiceGroup settings={settings} setSettings={setSettings} />
      <SettingsGroup title={t.translator.aiTitle}>
        <AiPluginRow plugin="ask" title={t.translator.quickAsk} description={t.translator.quickAskHint(isMacOS ? "Option+Shift+A" : "Alt+Shift+A")} />
        <AiPluginRow plugin="text-actions" title={t.translator.textActions} description={t.translator.textActionsHint(isMacOS ? "Option+Shift+S" : "Alt+Shift+S")} />
      </SettingsGroup>
    </>
  );
}
