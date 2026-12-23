import { useTranslation } from "../../../i18n";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import type { IslandSettings } from "../../../lib/settings/types";
import { isMacOS } from "../../../lib/platform";
import { GameModeAppsGroup } from "./GameModeAppsGroup";
import { NotFullscreenAppsGroup } from "./NotFullscreenAppsGroup";

export function GameModeSettingsSection({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const text = t.settings.gameMode;

  return (
    <>
    <SettingsGroup title={text.title} footer={<SettingsFootnote text={text.hint} />}>
      <SettingsToggleRow
        title={text.doNotDisturb}
        hint={text.doNotDisturbHint}
        checked={settings.gameDoNotDisturb}
        onChange={(gameDoNotDisturb) => onSettingsChange({ ...settings, gameDoNotDisturb })}
      />
      <SettingsToggleRow
        title={text.autoTuck}
        hint={text.autoTuckHint}
        checked={settings.gameAutoTuck}
        onChange={(gameAutoTuck) => onSettingsChange({ ...settings, gameAutoTuck })}
      />
    </SettingsGroup>
    <SettingsGroup title={text.windowTuck.title} footer={<SettingsFootnote text={text.windowTuck.hint} />}>
      <SettingsToggleRow
        title={text.windowTuck.maximized}
        hint={text.windowTuck.maximizedHint}
        checked={settings.maximizedAutoTuck}
        onChange={(maximizedAutoTuck) => onSettingsChange({ ...settings, maximizedAutoTuck })}
      />
      <SettingsToggleRow
        title={text.windowTuck.browser}
        hint={text.windowTuck.browserHint}
        checked={settings.browserAutoTuck}
        onChange={(browserAutoTuck) => onSettingsChange({ ...settings, browserAutoTuck })}
      />
    </SettingsGroup>
    <GameModeAppsGroup apps={settings.gameModeApps} onChange={(gameModeApps) => onSettingsChange({ ...settings, gameModeApps })} />
    {isMacOS ? null : <NotFullscreenAppsGroup apps={settings.notFullscreenApps} onChange={(notFullscreenApps) => onSettingsChange({ ...settings, notFullscreenApps })} />}
    </>
  );
}
