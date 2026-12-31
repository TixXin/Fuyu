import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsChoiceCards } from "../../../components/settings/SettingsChoiceCards";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { isMacOS } from "../../../lib/platform";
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
import { collapseModeForTrigger } from "../../../lib/settings/collapseModeForTrigger";
import { COLLAPSE_MODES } from "../../../lib/settings/settingsLimits";
import { PANEL_WHEEL_SWITCH_MODIFIERS } from "../../../lib/settings/settingsDefaults";
import { IslandGlyph } from "../../../components/settings/IslandGlyph";
import { HoverPreviewSettings } from "./HoverPreviewSettings";
import { ExpandStartPageRow } from "./ExpandStartPageRow";
import { PageCollapseModesRow } from "./PageCollapseModesRow";
import type { CollapseMode, ExpandTrigger, IslandSettings, PanelWheelSwitchModifiers } from "../../../lib/settings/types";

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
    <SettingsGroup title={expand.title}>
      <SettingsRow title={expand.trigger}>
        <SettingsChoiceCards<ExpandTrigger>
          value={settings.expandTrigger}
          ariaLabel={expand.trigger}
          options={[
            { value: "click", label: expand.click, hint: expand.clickHint, art: <IslandGlyph state="collapsed" pointer="click" /> },
            { value: "hover", label: expand.hover, hint: expand.hoverHint, art: <IslandGlyph state="expanded" pointer /> },
            { value: "preview", label: expand.preview, hint: expand.previewHint, art: <IslandGlyph state="collapsed" pointer /> },
            { value: "edgePush", label: expand.edgePush, hint: expand.edgePushHint, art: <IslandGlyph state="tucked" pointer /> },
          ]}
          onChange={(expandTrigger) => {
            const collapseMode = collapseModeForTrigger(settings.collapseMode, settings.expandTrigger, expandTrigger);
            update({ expandTrigger, collapseMode, clickCollapseOnLeave: collapseMode === "leave" });
          }}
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
      <SettingsRow
        title={expand.collapseMode}
        hint={expand.collapseModeHint}
        control={
          <SettingsSelect<CollapseMode>
            value={settings.collapseMode}
            options={COLLAPSE_MODES.map((value) => ({ value, label: expand.collapseModeOptions[value] }))}
            ariaLabel={expand.collapseMode}
            onChange={(collapseMode) => update({ collapseMode, clickCollapseOnLeave: collapseMode === "leave" })}
          />
        }
      />
      {(settings.collapseMode === "leave" || Object.values(settings.pageCollapseModes).includes("leave")) && (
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
      <PageCollapseModesRow settings={settings} update={update} />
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
      <ExpandStartPageRow settings={settings} update={update} />
      {onOpenPageKeys && (
        <SettingsRow
          searchable={false}
          title={expand.pageKeys}
          hint={expand.pageKeysHint}
          control={<SettingsLinkButton onClick={onOpenPageKeys}>{expand.pageKeysOpen}</SettingsLinkButton>}
        />
      )}
    </SettingsGroup>
  );
}
