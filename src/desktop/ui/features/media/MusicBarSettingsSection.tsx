import type { IslandSettings } from "../../lib/settings/types";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { IslandPlacementRow } from "../plugin-kernel/IslandPlacementRow";
import { useTranslation } from "../../i18n";

export function MusicBarSettingsSection({ settings, onSettingsChange }: { settings: IslandSettings; onSettingsChange: (settings: IslandSettings) => void }) {
  const text = useTranslation().settings.musicBar;

  return (
    <SettingsGroup title={text.title}>
      <IslandPlacementRow item="music" title={text.wave} />
      <SettingsToggleRow
        title={text.wheelReverse}
        hint={text.wheelReverseHint}
        checked={settings.musicWheelReverse}
        onChange={(musicWheelReverse) => onSettingsChange({ ...settings, musicWheelReverse })}
      />
    </SettingsGroup>
  );
}
