import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import {
  COLLAPSED_CENTER_CONFLICTS,
  COLLAPSED_HEIGHT_PRESETS,
  COLLAPSED_TEXT_ALIGNS,
  COLLAPSED_WIDTH_MODES,
  DEFAULT_SETTINGS,
  MAX_COLLAPSED_STRIP_PERCENT,
  MIN_COLLAPSED_FIXED_WIDTH,
  MIN_COLLAPSED_STRIP_PERCENT,
} from "../../../lib/settings/settings";
import type {
  CollapsedCenterConflict,
  CollapsedHeightPreset,
  CollapsedTextAlign,
  CollapsedWidthMode,
  IslandSettings,
} from "../../../lib/settings/types";
import { maxCollapsedBarWidth } from "../../island/layout";

const pixels = (value: number) => `${Math.round(value)} px`;
const percent = (value: number) => `${Math.round(value)}%`;

export function CollapsedBarRulesGroup({
  settings,
  notch,
  onSettingsChange,
}: {
  settings: IslandSettings;
  notch: boolean;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const rules = t.settings.collapsedItems.rules;
  const layout = t.settings.layout;
  const maxFixed = Math.max(settings.collapsedFixedWidth, maxCollapsedBarWidth(settings.collapsedScale));

  return (
    <SettingsGroup title={rules.title}>
      <SettingsRow
        title={rules.centerConflict}
        hint={rules.centerConflictHint}
        control={
          <SettingsChoice<CollapsedCenterConflict>
            value={settings.collapsedCenterConflict}
            options={COLLAPSED_CENTER_CONFLICTS.map((value) => ({ value, label: rules.centerConflictOptions[value] }))}
            ariaLabel={rules.centerConflict}
            onChange={(collapsedCenterConflict) => onSettingsChange({ ...settings, collapsedCenterConflict })}
          />
        }
      />
      <SettingsRow
        title={rules.textAlign}
        hint={rules.textAlignHint}
        control={
          <SettingsChoice<CollapsedTextAlign>
            value={settings.collapsedTextAlign}
            options={COLLAPSED_TEXT_ALIGNS.map((value) => ({ value, label: rules.textAlignOptions[value] }))}
            ariaLabel={rules.textAlign}
            onChange={(collapsedTextAlign) => onSettingsChange({ ...settings, collapsedTextAlign })}
          />
        }
      />
      <SettingsRow
        title={layout.collapsedWidthMode}
        hint={notch ? layout.collapsedWidthModeNotchHint : layout.collapsedWidthModeHint}
        control={
          <SettingsChoice<CollapsedWidthMode>
            value={settings.collapsedWidthMode}
            options={COLLAPSED_WIDTH_MODES.map((value) => ({ value, label: layout.collapsedWidthModeOptions[value] }))}
            ariaLabel={layout.collapsedWidthMode}
            disabled={notch}
            onChange={(collapsedWidthMode) => onSettingsChange({ ...settings, collapsedWidthMode })}
          />
        }
      />
      {!notch && settings.collapsedWidthMode === "fixed" && (
        <SettingsSliderRow
          title={layout.collapsedFixedWidth}
          hint={layout.collapsedFixedWidthHint}
          value={settings.collapsedFixedWidth}
          min={MIN_COLLAPSED_FIXED_WIDTH}
          max={maxFixed}
          step={2}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.collapsedFixedWidth}
          resetLabel={layout.resetToDefault}
          onChange={(collapsedFixedWidth) => onSettingsChange({ ...settings, collapsedFixedWidth })}
        />
      )}
      {!notch && settings.collapsedWidthMode === "strip" && (
        <SettingsSliderRow
          title={layout.collapsedStripPercent}
          hint={layout.collapsedStripPercentHint}
          description={settings.collapsedStripPercent >= 92 ? layout.collapsedStripWideWarning : undefined}
          value={settings.collapsedStripPercent}
          min={MIN_COLLAPSED_STRIP_PERCENT}
          max={MAX_COLLAPSED_STRIP_PERCENT}
          step={1}
          format={percent}
          defaultValue={DEFAULT_SETTINGS.collapsedStripPercent}
          resetLabel={layout.resetToDefault}
          onChange={(collapsedStripPercent) => onSettingsChange({ ...settings, collapsedStripPercent })}
        />
      )}
      <SettingsRow
        title={layout.collapsedHeightPreset}
        hint={layout.collapsedHeightPresetHint}
        control={
          <SettingsChoice<CollapsedHeightPreset>
            value={settings.collapsedHeightPreset}
            options={COLLAPSED_HEIGHT_PRESETS.map((value) => ({ value, label: layout.collapsedHeightPresetOptions[value] }))}
            ariaLabel={layout.collapsedHeightPreset}
            disabled={notch}
            onChange={(collapsedHeightPreset) => onSettingsChange({ ...settings, collapsedHeightPreset })}
          />
        }
      />
      <SettingsToggleRow
        title={rules.showQuietButton}
        hint={rules.showQuietButtonHint}
        checked={settings.collapsedShowQuietButton}
        onChange={(collapsedShowQuietButton) => onSettingsChange({ ...settings, collapsedShowQuietButton })}
      />
    </SettingsGroup>
  );
}
