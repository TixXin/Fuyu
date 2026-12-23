import { useEffect, useRef, useState } from "react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { setBuiltinConfig } from "../plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { getLocalApiPluginTools } from "./api";
import { OWNER } from "./plugin/owner.ts";
import { afterSwitch, normalizePluginTools, toolEnabled, toolKeysOf, TOOLS_OFF_KEY, TOOLS_ON_KEY, toolSwitch, type LocalApiPluginTool, type ToolChoices } from "./pluginTools.ts";

const SHORT_SCHEMA = 200;

export function LocalApiPluginTools({ disabled = false }: { disabled?: boolean }) {
  const t = useTranslation().settings.localApi;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const plugins = useBuiltinPlugins();
  const [tools, setTools] = useState<LocalApiPluginTool[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const config = plugins?.find((item) => item.id === OWNER)?.config;
  const choices = { off: toolKeysOf(config?.[TOOLS_OFF_KEY]), on: toolKeysOf(config?.[TOOLS_ON_KEY]) };

  const wanted = useRef<ToolChoices | null>(null);
  const saving = useRef<Promise<void>>(Promise.resolve());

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

  const save = (tool: LocalApiPluginTool, enabled: boolean) => {
    setFailure(null);
    const changes = toolSwitch(tool, wanted.current ?? choices, enabled);
    const next = afterSwitch(wanted.current ?? choices, changes);
    wanted.current = next;
    saving.current = saving.current
      .then(async () => {
        for (const [field, value] of changes) await setBuiltinConfig(OWNER, field, value);
      })
      .catch((reason: unknown) => {
        wanted.current = null;
        setFailure(errorText(reason));
      })
      .finally(() => {
        if (wanted.current === next) wanted.current = null;
      });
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
              <span> {tool.official ? t.pluginToolOfficial : t.pluginToolThirdParty}</span>
              <span className="settings-row__mono"> {tool.plugin} · {tool.name}</span>
              {tool.schemaLength > SHORT_SCHEMA ? <span> {t.pluginToolSchema(tool.schemaLength)}</span> : null}
            </>
          }
          checked={toolEnabled(tool, choices)}
          searchable={false}
          onChange={(checked) => save(tool, checked)}
        />
      ))}
    </SettingsGroup>
  );
}
