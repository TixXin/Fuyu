import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { DEFAULT_SETTINGS } from "../../../lib/settings/settingsDefaults";
import { MIN_NOTCH_WING_MAX } from "../../../lib/settings/settingsLimits";
import type { IslandSettings } from "../../../lib/settings/types";
import { maxNotchWingWidth } from "../../island/layout";
import { useIslandNotchInfo } from "../useIslandNotchShown";
import { NotchSettings } from "./notch/NotchSettings";
import { NotchTextRows } from "./NotchTextRows";
import { TextOrderRows } from "./TextOrderRows";

export function DisplaySettingsSection({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const notch = useIslandNotchInfo();
  const notchShown = notch !== null;
  const notchWingMaxLimit = Math.max(settings.notchWingMax, maxNotchWingWidth(settings.collapsedScale, { notchWidth: notch?.width }));
  const lyricsOff = !settings.musicEnabled || !settings.lyricsOnIsland;

  const notchGroups = (
    <>
      <NotchSettings settings={settings} onSettingsChange={onSettingsChange} />
      <NotchTextRows lyricsOff={lyricsOff} disabled={!settings.showCollapsedText} />
    </>
  );

  return (
    <>
      <SettingsGroup title={t.settings.layout.displayTitle}>
        <SettingsToggleRow
          title={t.settings.layout.showCollapsedText}
          checked={settings.showCollapsedText}
          onChange={(showCollapsedText) => onSettingsChange({ ...settings, showCollapsedText })}
        />
        <SettingsToggleRow
          title={t.settings.layout.showTitle}
          checked={settings.showTitle}
          onChange={(showTitle) => onSettingsChange({ ...settings, showTitle })}
        />
        <SettingsToggleRow
          title={t.settings.layout.collapsedOverflowMore}
          hint={t.settings.layout.collapsedOverflowMoreHint}
          checked={settings.collapsedOverflowMore}
          onChange={(collapsedOverflowMore) => onSettingsChange({ ...settings, collapsedOverflowMore })}
        />
        {isMacOS && (
          <SettingsSliderRow
            title={t.settings.layout.notchWingMax}
            hint={t.settings.layout.notchWingMaxHint}
            value={settings.notchWingMax}
            min={MIN_NOTCH_WING_MAX}
            max={notchWingMaxLimit}
            step={2}
            format={(value) => `${value} px`}
            defaultValue={DEFAULT_SETTINGS.notchWingMax}
            resetLabel={t.settings.layout.resetToDefault}
            onChange={(notchWingMax) => onSettingsChange({ ...settings, notchWingMax })}
          />
        )}
      </SettingsGroup>
      <TextOrderRows lyricsPriority={settings.lyricsIslandPriority} lyricsOff={lyricsOff} disabled={!settings.showCollapsedText} />
      {notchShown ? notchGroups : isMacOS && <SettingsAdvanced label={t.settings.layout.notchOther}>{notchGroups}</SettingsAdvanced>}
    </>
  );
}
