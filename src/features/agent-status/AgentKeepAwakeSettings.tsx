import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";
import {
  keepAwakeStatusText,
  selectedManualOption,
  type KeepAwakeManualOption,
} from "./keep-awake/model";
import { useKeepAwakeState } from "./keep-awake/useKeepAwake";

const MANUAL_OPTIONS: readonly KeepAwakeManualOption[] = ["off", "30", "60", "120", "indefinite"];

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
        description={text.autoHint}
        checked={settings.agentKeepAwake}
        onChange={(agentKeepAwake) => onSettingsChange({ ...settings, agentKeepAwake })}
      />
      <SettingsToggleRow
        title={text.displayToggle}
        description={text.displayHint}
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
