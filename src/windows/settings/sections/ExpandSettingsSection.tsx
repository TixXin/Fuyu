import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsChoiceCards } from "../../../components/settings/SettingsChoiceCards";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { isMacOS } from "../../../lib/platform";
import { previewIslandHaptic } from "../../../lib/settings/api";
import {
  DEFAULT_HOVER_COLLAPSE_DELAY_MS,
  DEFAULT_HOVER_EXPAND_DELAY_MS,
  DEFAULT_HOVER_SWITCH_DELAY_MS,
  MAX_HOVER_COLLAPSE_DELAY_MS,
  MAX_HOVER_EXPAND_DELAY_MS,
  MAX_HOVER_SWITCH_DELAY_MS,
  MIN_HOVER_COLLAPSE_DELAY_MS,
  MIN_HOVER_EXPAND_DELAY_MS,
  MIN_HOVER_SWITCH_DELAY_MS,
} from "../../../lib/settings/settings";
import { PANEL_WHEEL_SWITCH_MODIFIERS } from "../../../lib/settings/settingsDefaults";
import { IslandGlyph } from "../../../components/settings/IslandGlyph";
import { HoverPreviewSettings } from "./HoverPreviewSettings";
import { IslandMotionRow } from "./IslandMotionRow";
import { IslandHoverRow } from "./IslandHoverRow";
import { WidgetEntranceRow } from "./WidgetEntranceRow";
import { PageSwitchGroup } from "./PageSwitchGroup";
import type { ExpandTrigger, HoverHapticStrength, IslandSettings, PanelWheelSwitchModifiers } from "../../../lib/settings/types";

export function ExpandSettingsSection({
  settings,
  onSettingsChange,
  onOpenPageKeys,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenPageKeys?: () => void;
}) {
  const t = useTranslation();
  const layout = t.settings.layout;
  const expand = t.settings.expand;
  const update = (patch: Partial<IslandSettings>) => onSettingsChange({ ...settings, ...patch });
  const delay = (ms: number) => (ms === 0 ? expand.instant : layout.seconds(Number((ms / 1000).toFixed(2))));

  return (
    <>
      <SettingsGroup title={expand.title}>
        <SettingsRow title={expand.trigger}>
          <SettingsChoiceCards<ExpandTrigger>
            value={settings.expandTrigger}
            ariaLabel={expand.trigger}
            options={[
              { value: "click", label: expand.click, hint: expand.clickHint, art: <IslandGlyph state="collapsed" pointer="click" /> },
              { value: "hover", label: expand.hover, hint: expand.hoverHint, art: <IslandGlyph state="expanded" pointer /> },
              { value: "preview", label: expand.preview, hint: expand.previewHint, art: <IslandGlyph state="collapsed" pointer /> },
            ]}
            onChange={(expandTrigger) => update({ expandTrigger })}
          />
        </SettingsRow>
        {(settings.expandTrigger === "hover" || settings.expandTrigger === "preview") && (
          <SettingsSliderRow
            indent
            title={expand.hoverDelay}
            value={settings.hoverExpandDelayMs}
            min={MIN_HOVER_EXPAND_DELAY_MS}
            max={MAX_HOVER_EXPAND_DELAY_MS}
            step={50}
            format={delay}
            defaultValue={DEFAULT_HOVER_EXPAND_DELAY_MS}
            resetLabel={layout.resetToDefault}
            onChange={(hoverExpandDelayMs) => update({ hoverExpandDelayMs })}
          />
        )}
        {settings.expandTrigger === "preview" && (
          <HoverPreviewSettings settings={settings} onChange={update} />
        )}
        {(settings.expandTrigger === "click" || settings.expandTrigger === "preview") && (
          <SettingsToggleRow
            indent
            title={expand.clickCollapseOnLeave}
            checked={settings.clickCollapseOnLeave}
            onChange={(clickCollapseOnLeave) => update({ clickCollapseOnLeave })}
          />
        )}
        {(settings.expandTrigger === "hover" || settings.clickCollapseOnLeave) && (
          <SettingsSliderRow
            indent
            title={expand.hoverCollapseDelay}
            value={settings.hoverCollapseDelayMs}
            min={MIN_HOVER_COLLAPSE_DELAY_MS}
            max={MAX_HOVER_COLLAPSE_DELAY_MS}
            step={50}
            format={delay}
            defaultValue={DEFAULT_HOVER_COLLAPSE_DELAY_MS}
            resetLabel={layout.resetToDefault}
            onChange={(hoverCollapseDelayMs) => update({ hoverCollapseDelayMs })}
          />
        )}
        <SettingsToggleRow
          title={expand.hoverSwitchPage}
          hint={expand.hoverSwitchPageHint}
          checked={settings.hoverSwitchPage}
          onChange={(hoverSwitchPage) => update({ hoverSwitchPage })}
        />
        {settings.hoverSwitchPage && (
          <SettingsSliderRow
            indent
            title={expand.hoverSwitchDelay}
            value={settings.hoverSwitchDelayMs}
            min={MIN_HOVER_SWITCH_DELAY_MS}
            max={MAX_HOVER_SWITCH_DELAY_MS}
            step={50}
            format={delay}
            defaultValue={DEFAULT_HOVER_SWITCH_DELAY_MS}
            resetLabel={layout.resetToDefault}
            onChange={(hoverSwitchDelayMs) => update({ hoverSwitchDelayMs })}
          />
        )}
        <SettingsToggleRow
          title={expand.wheelSwitchPage}
          hint={expand.wheelSwitchPageHint}
          checked={settings.wheelSwitchPage}
          onChange={(wheelSwitchPage) => update({ wheelSwitchPage })}
        />
        <SettingsRow
          title={expand.panelWheelSwitch}
          hint={expand.panelWheelSwitchHint}
          control={
            <SettingsChoice<PanelWheelSwitchModifiers>
              value={settings.panelWheelSwitchModifiers}
              options={PANEL_WHEEL_SWITCH_MODIFIERS.map((value) => ({
                value,
                label:
                  isMacOS && value === "Alt"
                    ? expand.panelWheelSwitchMacAlt
                    : isMacOS && value === "Ctrl"
                      ? expand.panelWheelSwitchMacCtrl
                      : expand.panelWheelSwitchOptions[value],
              }))}
              ariaLabel={expand.panelWheelSwitch}
              onChange={(panelWheelSwitchModifiers) => update({ panelWheelSwitchModifiers })}
            />
          }
        />
        <SettingsToggleRow
          title={expand.rememberLastPage}
          checked={settings.rememberLastPage}
          onChange={(rememberLastPage) => update({ rememberLastPage })}
        />
        {onOpenPageKeys && (
          <SettingsRow
            searchable={false}
            title={expand.pageKeys}
            hint={expand.pageKeysHint}
            control={<SettingsLinkButton onClick={onOpenPageKeys}>{expand.pageKeysOpen}</SettingsLinkButton>}
          />
        )}
      </SettingsGroup>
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
