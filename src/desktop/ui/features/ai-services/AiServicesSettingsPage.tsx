import { useState } from "react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsDisabledArea, SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { AiPluginRow } from "./AiPluginRow";
import { AiPurposeOverridesGroup } from "./AiPurposeOverridesGroup";
import { AiServiceGroup } from "./AiServiceGroup";
import { McpServersGroup } from "./mcp/McpServersGroup";
import { OWNER } from "./plugin/owner.ts";
import { useTranslationSettings } from "../../lib/ai-services/useTranslationSettings";
import { useAiServiceSync } from "./useAiServiceSync";

function DefaultService() {
  const [translation, setTranslation] = useTranslationSettings();
  const [secretRevision, setSecretRevision] = useState(0);
  useAiServiceSync(translation.customBaseUrl);
  return (
    <>
      <AiServiceGroup settings={translation} setSettings={setTranslation} onSecretChange={() => setSecretRevision((value) => value + 1)} />
      <AiPurposeOverridesGroup settings={translation} setSettings={setTranslation} secretRevision={secretRevision} />
    </>
  );
}

export function AiServicesSettingsPage() {
  const t = useTranslation();
  const text = t.settings.translation;
  const plugins = useBuiltinPlugins();
  const on = isBuiltinEnabled(plugins, OWNER, true);
  return (
    <>
      <section className="settings-group">
        <div className="settings-group__footer">
          <SettingsFootnote text={text.aiIntro} />
        </div>
      </section>
      {!on && (
        <SettingsGroup>
          <SettingsToggleRow
            searchable={false}
            title={text.aiOffTitle}
            description={text.aiOffHint}
            checked={false}
            onChange={(next) => void switchBuiltinPlugin(OWNER, next).catch(() => undefined)}
          />
        </SettingsGroup>
      )}
      <SettingsDisabledArea disabled={!on}>
        {on && <DefaultService />}
        <SettingsGroup title={t.translator.aiTitle}>
          <AiPluginRow plugin="ask" title={t.translator.quickAsk} hint={t.translator.quickAskHint(shortcutLabel("Alt+Shift+A"))} />
          <AiPluginRow plugin="text-actions" title={t.translator.textActions} hint={t.translator.textActionsHint(shortcutLabel("Alt+Shift+S"))} />
        </SettingsGroup>
        {on && <McpServersGroup />}
      </SettingsDisabledArea>
    </>
  );
}
