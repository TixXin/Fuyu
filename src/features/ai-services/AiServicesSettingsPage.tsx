import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsDisabledArea, SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import type { IslandSettings } from "../../lib/settings/types";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { AiPluginRow } from "./AiPluginRow";
import { AiServiceGroup } from "./AiServiceGroup";
import { OWNER } from "./plugin/owner.ts";
import { useTranslationSettings } from "../../lib/ai-services/useTranslationSettings";
import { useAiServiceSync } from "./useAiServiceSync";

function DefaultService() {
  const [translation, setTranslation] = useTranslationSettings();
  useAiServiceSync(translation.customBaseUrl);
  return <AiServiceGroup settings={translation} setSettings={setTranslation} />;
}

export function AiServicesSettingsPage({ settings }: { settings: IslandSettings }) {
  const t = useTranslation();
  const text = t.settings.translation;
  const plugins = useBuiltinPlugins();
  const aiOn = isBuiltinEnabled(plugins, OWNER, true);
  const translationOn = isBuiltinEnabled(plugins, "translation", settings.translationEnabled);
  const on = aiOn && translationOn;
  const blockedBy = !aiOn ? OWNER : "translation";
  return (
    <>
      <section className="settings-group">
        <SettingsFootnote text={text.aiIntro} />
      </section>
      {!on && (
        <SettingsGroup>
          <SettingsToggleRow
            searchable={false}
            title={text.aiOffTitle}
            description={text.aiOffHint}
            checked={false}
            onChange={(next) => void switchBuiltinPlugin(blockedBy, next).catch(() => undefined)}
          />
        </SettingsGroup>
      )}
      <SettingsDisabledArea disabled={!on}>
        {on && <DefaultService />}
        <SettingsGroup title={t.translator.aiTitle}>
          <AiPluginRow plugin="ask" title={t.translator.quickAsk} description={t.translator.quickAskHint(isMacOS ? "Option+Shift+A" : "Alt+Shift+A")} />
          <AiPluginRow plugin="text-actions" title={t.translator.textActions} description={t.translator.textActionsHint(isMacOS ? "Option+Shift+S" : "Alt+Shift+S")} />
        </SettingsGroup>
      </SettingsDisabledArea>
    </>
  );
}
