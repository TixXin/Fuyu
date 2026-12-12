import { useEffect, useId, useState } from "react";
import { SettingsAdvanced } from "../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsNumberRow } from "../../components/settings/SettingsNumberRow";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { IslandPlacementRow } from "../plugin-kernel/IslandPlacementRow";
import { switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";
import {
  COLLAPSED_USAGE_BAR_MODES,
  COLLAPSED_USAGE_BAR_THRESHOLDS,
  type CollapsedUsageBarMode,
} from "./compactBar";
import { OWNER } from "./plugin/owner.ts";
import { isPlan, PlanKeyField } from "./PlanKeyFields";
import { USAGE_INTERVAL } from "./usageConfig.ts";
import { HOVER_USAGE_PROVIDERS, USAGE_PROVIDERS } from "./usageRing";
import { UsageStyleRows } from "./UsageStyleRows";
import { useUsageConfig } from "./useUsageConfig";
import "./UsageSettingsGroup.css";

function ProxyRow({ proxy, onChange }: { proxy: string; onChange: (proxy: string) => void }) {
  const text = useTranslation().claudeUsage.settings;
  const [draft, setDraft] = useState(proxy);
  useEffect(() => setDraft(proxy), [proxy]);
  const commit = () => draft.trim() !== proxy && onChange(draft.trim());
  return (
    <SettingsRow indent title={text.proxy} hint={isMacOS ? text.proxyHintMac : text.proxyHint}>
      <SettingsInput
        type="url"
        monospace
        autoComplete="off"
        aria-label={text.proxy}
        placeholder="http://127.0.0.1:7890"
        value={draft}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onBlur={commit}
        onKeyDown={(event) => event.key === "Enter" && commit()}
      />
    </SettingsRow>
  );
}

export function UsageSettingsGroup() {
  const switchId = useId();
  const t = useTranslation();
  const text = t.claudeUsage.settings;
  const [config, update] = useUsageConfig();
  const allOff = [...USAGE_PROVIDERS, ...HOVER_USAGE_PROVIDERS].every((provider) => !config.providers[provider.id]);
  const plans = USAGE_PROVIDERS.filter(isPlan).filter((provider) => config.providers[provider.id]);
  return (
    <>
      <SettingsGroup
        title={text.title}
        action={<SettingsSwitch id={switchId} ariaLabel={text.title} checked onChange={(on) => void switchBuiltinPlugin(OWNER, on).catch(() => undefined)} />}
        hint={text.hint}
        footer={<SettingsFootnote text={text.footer} />}
      >
        {allOff ? (
          <>
            <SettingsRow searchable={false} title={text.allOff} description={text.allOffHint} />
            <UsageStyleRows />
          </>
        ) : (
          <IslandPlacementRow item="usage:" />
        )}
        {plans.length > 0 && (
          <SettingsAdvanced label={text.planKeys}>
            {plans.map((provider) => <PlanKeyField key={provider.id} provider={provider} />)}
          </SettingsAdvanced>
        )}
      </SettingsGroup>

      <SettingsGroup title={text.optionsTitle}>
        <SettingsRow
          title={text.compactBar}
          since="off"
          hint={text.compactBarHint}
          control={
            <SettingsChoice<CollapsedUsageBarMode>
              value={config.collapsedBar}
              ariaLabel={text.compactBar}
              options={COLLAPSED_USAGE_BAR_MODES.map((mode) => ({ value: mode, label: text.compactBarModes[mode] }))}
              onChange={(mode) => update("collapsedBar", mode)}
            />
          }
        />
        {config.collapsedBar === "high" ? (
          <SettingsRow
            indent
            title={text.compactBarThreshold}
            hint={text.compactBarThresholdHint}
            control={
              <SettingsSelect
                value={String(config.collapsedBarThreshold)}
                ariaLabel={text.compactBarThreshold}
                options={COLLAPSED_USAGE_BAR_THRESHOLDS.map((percent) => ({
                  value: String(percent),
                  label: text.compactBarThresholdValue(percent),
                }))}
                onChange={(value) => update("collapsedBarThreshold", Number(value))}
              />
            }
          />
        ) : null}
        <SettingsAdvanced label={text.askTitle}>
          <SettingsToggleRow title={text.askAnthropic} hint={text.askAnthropicHint} checked={config.askAnthropic} onChange={(on) => update("askAnthropic", on)} />
          {config.askAnthropic ? null : <SettingsToggleRow title={text.askWhenStale} hint={text.askWhenStaleHint} checked={config.askWhenStale} onChange={(on) => update("askWhenStale", on)} />}
          {config.askAnthropic || config.askWhenStale ? <ProxyRow proxy={config.proxy} onChange={(proxy) => update("proxy", proxy)} /> : null}
          {config.askAnthropic ? <SettingsNumberRow indent title={text.interval} value={config.intervalMinutes} min={USAGE_INTERVAL.min} max={USAGE_INTERVAL.max} unit={text.minutes} onChange={(minutes) => update("intervalMinutes", minutes)} /> : null}
        </SettingsAdvanced>
      </SettingsGroup>
    </>
  );
}
