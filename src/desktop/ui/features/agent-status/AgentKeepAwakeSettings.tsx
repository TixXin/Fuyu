import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import type { AgentKeepAwakeScope } from "./agentSettings";
import type { IslandSettings } from "../../lib/settings/types";
import {
  keepAwakeStatusText,
  selectedManualOption,
  type KeepAwakeManualOption,
} from "./keep-awake/model";
import { useKeepAwakeState } from "./keep-awake/useKeepAwake";

const MANUAL_OPTIONS: readonly KeepAwakeManualOption[] = ["off", "30", "60", "120", "indefinite"];
const SCOPE_OPTIONS: readonly AgentKeepAwakeScope[] = ["mobileConnected", "always"];

export function AgentKeepAwakeSettings({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const text = t.settings.agent.keepAwake;
  const labels = t.agent.sessions.keepAwake;
  const { snapshot, now, error, setManual } = useKeepAwakeState();
  const statusText = keepAwakeStatusText(snapshot, now, labels.status);
  const selected = selectedManualOption(snapshot, now);

  return (
    <SettingsGroup title={text.title} footer={error ?? text.footer}>
      <SettingsToggleRow
        title={text.autoToggle}
        hint={text.autoHint}
        checked={settings.agentKeepAwake}
        onChange={(agentKeepAwake) => onSettingsChange({ ...settings, agentKeepAwake })}
      />
      {settings.agentKeepAwake && (
        <>
          <SettingsRow
            indent
            title={text.scopeTitle}
            hint={text.scopeHint}
            control={
              <SettingsChoice<AgentKeepAwakeScope>
                value={settings.agentKeepAwakeScope}
                ariaLabel={text.scopeTitle}
                options={SCOPE_OPTIONS.map((value) => ({ value, label: text.scopeOptions[value] }))}
                onChange={(agentKeepAwakeScope) => onSettingsChange({ ...settings, agentKeepAwakeScope })}
              />
            }
          />
          <SettingsToggleRow
            indent
            title={text.batteryToggle}
            hint={text.batteryHint}
            checked={settings.agentKeepAwakeOnBattery}
            onChange={(agentKeepAwakeOnBattery) => onSettingsChange({ ...settings, agentKeepAwakeOnBattery })}
          />
        </>
      )}
      <SettingsToggleRow
        title={text.displayToggle}
        hint={text.displayHint}
        checked={settings.agentKeepAwakeDisplay}
        onChange={(agentKeepAwakeDisplay) => onSettingsChange({ ...settings, agentKeepAwakeDisplay })}
      />
      <SettingsRow
        title={text.manualTitle}
        description={statusText}
        control={
          <SettingsChoice<KeepAwakeManualOption>
            value={selected}
            ariaLabel={text.manualTitle}
            options={MANUAL_OPTIONS.map((value) => ({ value, label: labels.presets[value] }))}
            onChange={setManual}
          />
        }
      />
    </SettingsGroup>
  );
}
