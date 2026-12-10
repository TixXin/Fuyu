import { useEffect, useState } from "react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { setBuiltinConfig } from "../plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { getLocalApiPluginTools } from "./api";
import { OWNER } from "./plugin/owner.ts";
import { normalizePluginTools, TOOLS_OFF_KEY, toolsOffOf, toolsOffValue, type LocalApiPluginTool } from "./pluginTools.ts";

export function LocalApiPluginTools({ disabled = false }: { disabled?: boolean }) {
  const t = useTranslation().settings.localApi;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const plugins = useBuiltinPlugins();
  const [tools, setTools] = useState<LocalApiPluginTool[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const off = toolsOffOf(plugins?.find((item) => item.id === OWNER)?.config[TOOLS_OFF_KEY]);

  useEffect(() => {
    let live = true;
    if (disabled) {
      setTools([]);
      return;
    }
    void getLocalApiPluginTools().then(
      (payload) => {
        if (live) setTools(normalizePluginTools(payload));
      },
      () => {
        if (live) setTools([]);
      },
    );
    return () => {
      live = false;
    };
  }, [disabled]);

  if (tools.length === 0) return null;

  const save = (key: string, enabled: boolean) => {
    setFailure(null);
    void setBuiltinConfig(OWNER, TOOLS_OFF_KEY, toolsOffValue(off, key, enabled)).catch((reason: unknown) => setFailure(errorText(reason)));
  };

  return (
    <SettingsGroup title={t.pluginToolsTitle} hint={t.pluginToolsHint} footer={failure ? <SettingsFootnote text={failure} /> : undefined}>
      {tools.map((tool) => (
        <SettingsToggleRow
          key={tool.key}
          title={`${tool.title[locale === "en" ? "en" : "zh-CN"]} · ${tool.pluginName}`}
          description={
            <>
              {tool.description}
              <span className="settings-row__mono"> {tool.name}</span>
            </>
          }
          checked={!off.includes(tool.key)}
          searchable={false}
          onChange={(checked) => save(tool.key, checked)}
        />
      ))}
    </SettingsGroup>
  );
}
