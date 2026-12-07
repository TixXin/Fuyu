import { useEffect } from "react";
import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { refreshScheduler } from "../../../lib/refresh-scheduler/scheduler";
import { usePowerModeSnapshot, usePowerMotionAttribute, useSystemLowPowerSync } from "../../../lib/refresh-scheduler/usePowerMode";
import type { IslandSettings, PowerMode } from "../../../lib/settings/types";

export function PowerModeSettingsSection({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const text = t.settings.powerMode;
  useSystemLowPowerSync();
  const snapshot = usePowerModeSnapshot();

  useEffect(() => {
    refreshScheduler.setUserPowerMode(settings.powerMode);
  }, [settings.powerMode]);

  usePowerMotionAttribute(snapshot.effectiveMode === "saver");

  const modeHint =
    settings.powerMode === "normal"
      ? text.normalHint
      : settings.powerMode === "saver"
        ? text.saverHint
        : text.smartHint;
  const lowPowerOverride = snapshot.systemLowPower && settings.powerMode !== "saver";

  return (
    <SettingsGroup title={text.title} footer={<SettingsFootnote text={text.hint} />}>
      <SettingsRow
        title={text.label}
        description={lowPowerOverride ? `${modeHint} ${text.systemLowPowerActive}` : modeHint}
        control={
          <SettingsChoice<PowerMode>
            value={settings.powerMode}
            ariaLabel={text.label}
            options={[
              { value: "normal", label: text.normal },
              { value: "smart", label: text.smart },
              { value: "saver", label: text.saver },
            ]}
            onChange={(powerMode) => onSettingsChange({ ...settings, powerMode })}
          />
        }
      />
    </SettingsGroup>
  );
}
