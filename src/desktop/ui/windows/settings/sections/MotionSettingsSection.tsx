import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { isMacOS } from "../../../lib/platform";
import { previewIslandHaptic } from "../../../lib/settings/api";
import type { HoverHapticStrength, IslandSettings } from "../../../lib/settings/types";
import { IslandHoverRow } from "./IslandHoverRow";
import { IslandMotionRow } from "./IslandMotionRow";
import { PageSwitchGroup } from "./PageSwitchGroup";
import { WidgetEntranceRow } from "./WidgetEntranceRow";

export function MotionSettingsSection({ settings, onSettingsChange }: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const expand = useTranslation().settings.expand;
  const update = (patch: Partial<IslandSettings>) => onSettingsChange({ ...settings, ...patch });

  return (
    <>
      <SettingsGroup title={expand.motion}>
        <IslandMotionRow
          value={settings.islandMotion}
          bounce={settings.islandBounce}
          speed={settings.islandMotionSpeed}
          showBounce={settings.islandMotion === "pop"}
          islandColor={settings.islandBackgroundColor}
          onChange={(islandMotion) => update({ islandMotion })}
          onBounceChange={(islandBounce) => update({ islandBounce })}
          onSpeedChange={(islandMotionSpeed) => update({ islandMotionSpeed })}
        />
        <IslandHoverRow value={settings.islandHover} bounce={settings.islandBounce} islandColor={settings.islandBackgroundColor} onChange={(islandHover) => update({ islandHover })} />
        {isMacOS && (
          <SettingsToggleRow
            title={expand.hoverHaptic}
            hint={expand.hoverHapticHint}
            checked={settings.hoverHaptic}
            onChange={(hoverHaptic) => {
              update({ hoverHaptic });
              if (hoverHaptic) void previewIslandHaptic(settings.hoverHapticStrength).catch(() => {});
            }}
          />
        )}
        {isMacOS && settings.hoverHaptic && (
          <SettingsRow
            indent
            title={expand.hoverHapticStrength}
            control={
              <SettingsChoice<HoverHapticStrength>
                value={settings.hoverHapticStrength}
                options={[
                  { value: "light", label: expand.hoverHapticLight },
                  { value: "medium", label: expand.hoverHapticMedium },
                  { value: "strong", label: expand.hoverHapticStrong },
                ]}
                ariaLabel={expand.hoverHapticStrength}
                onChange={(hoverHapticStrength) => {
                  update({ hoverHapticStrength });
                  void previewIslandHaptic(hoverHapticStrength).catch(() => {});
                }}
              />
            }
          />
        )}
        <WidgetEntranceRow value={settings.widgetEntrance} onChange={(widgetEntrance) => update({ widgetEntrance })} />
        <SettingsToggleRow
          title={expand.widgetData}
          hint={expand.widgetDataHint}
          checked={settings.widgetDataMotion}
          onChange={(widgetDataMotion) => update({ widgetDataMotion })}
        />
        <SettingsToggleRow
          title={expand.noticePulse}
          hint={expand.noticePulseHint}
          checked={settings.noticePulse}
          onChange={(noticePulse) => update({ noticePulse })}
        />
      </SettingsGroup>
      <PageSwitchGroup settings={settings} update={update} />
    </>
  );
}
