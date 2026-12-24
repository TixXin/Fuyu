import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import {
  COLLAPSED_EDGE_RESIZES,
  COLLAPSED_HEIGHT_PRESETS,
  COLLAPSED_WIDTH_MODES,
  DEFAULT_SETTINGS,
  MAX_COLLAPSED_STRIP_PERCENT,
  MAX_ISLAND_CORNER_RADIUS,
  MAX_TOP_FILLET_RADIUS,
  MIN_COLLAPSED_FIXED_WIDTH,
  MIN_COLLAPSED_STRIP_PERCENT,
  MIN_COLLAPSED_WIDTH_EXTRA,
  MIN_ISLAND_CORNER_RADIUS,
  MIN_MAX_PANEL_HEIGHT,
  MIN_PANEL_WIDTH,
  MIN_TOP_FILLET_RADIUS,
} from "../../../lib/settings/settings";
import { isMacOS } from "../../../lib/platform";
import { FUYU_PAGE_ID } from "../../../lib/settings/customPanels";
import { MIN_PAGE_PANEL_HEIGHT, withPageSize } from "../../../lib/settings/pageSizes";
import { maxPanelHeightFor, maxPanelWidthFor } from "../../../lib/settings/panelRoom";
import { maxCollapsedBarWidth, maxCollapsedWidthExtra } from "../../island/layout";
import { panelSizeForSettings } from "../../island/pageSize";
import type { CollapsedEdgeResize, CollapsedHeightPreset, CollapsedWidthMode, IslandCornerShape, IslandSettings } from "../../../lib/settings/types";
import { useIslandNotchShown } from "../useIslandNotchShown";
import { PageSizesRows } from "./PageSizesRows";
import { useIslandDock } from "./useIslandDock";

const scale = (value: number) => `${value.toFixed(2)}x`;
const pixels = (value: number) => `${Math.round(value)} px`;
const percent = (value: number) => `${Math.round(value)}%`;
const signedPixels = (value: number) => `${value > 0 ? "+" : ""}${Math.round(value)} px`;

type LayoutSectionProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onPreviewIsland?: (expanded: boolean) => void;
};

function changeWith({ onSettingsChange, onPreviewIsland }: LayoutSectionProps) {
  return (next: IslandSettings, previewExpanded?: boolean) => {
    onSettingsChange(next);
    if (previewExpanded !== undefined) {
      onPreviewIsland?.(previewExpanded);
    }
  };
}

export function SizeSettingsSection(props: LayoutSectionProps) {
  const { settings } = props;
  const { layout: text, position } = useTranslation().settings;
  const change = changeWith(props);
  const notch = useIslandNotchShown();
  const { onTaskbar } = useIslandDock();
  const fitted = notch || onTaskbar;
  const offTaskbar = onTaskbar ? position.notOnTaskbar : undefined;
  const maxFixed = Math.max(settings.collapsedFixedWidth, maxCollapsedBarWidth(settings.collapsedScale));
  const panel = panelSizeForSettings(settings);
  const ownSizes = settings.sharePageSize ? 0 : Object.keys(settings.pageSizes).length;
  const resizePanel = (width: number, height: number) => {
    if (settings.sharePageSize) {
      change({ ...settings, pageSizes: withPageSize(settings.pageSizes, FUYU_PAGE_ID, { width, height }) }, true);
    } else {
      change({ ...settings, panelWidth: width, maxPanelHeight: height }, true);
    }
  };

  return (
      <>
      <SettingsGroup title={text.collapsedSizeTitle}>
        <SettingsSliderRow
          title={text.collapsedScale}
          value={settings.collapsedScale}
          min={0.75}
          max={1.4}
          step={0.01}
          format={scale}
          defaultValue={DEFAULT_SETTINGS.collapsedScale}
          resetLabel={text.resetToDefault}
          onChange={(collapsedScale) => change({ ...settings, collapsedScale }, false)}
        />
        <SettingsRow
          title={text.collapsedWidthMode}
          hint={notch ? text.collapsedWidthModeNotchHint : text.collapsedWidthModeHint}
          description={offTaskbar}
          control={
            <SettingsChoice<CollapsedWidthMode>
              value={settings.collapsedWidthMode}
              options={COLLAPSED_WIDTH_MODES.map((value) => ({ value, label: text.collapsedWidthModeOptions[value] }))}
              ariaLabel={text.collapsedWidthMode}
              disabled={fitted}
              onChange={(collapsedWidthMode) => change({ ...settings, collapsedWidthMode }, false)}
            />
          }
        />
        {(fitted || settings.collapsedWidthMode === "auto") && (
          <SettingsSliderRow
            title={text.collapsedWidthExtra}
            since="off"
            hint={text.collapsedWidthHint}
            value={settings.collapsedWidthExtra}
            min={MIN_COLLAPSED_WIDTH_EXTRA}
            max={Math.max(settings.collapsedWidthExtra, maxCollapsedWidthExtra(settings.collapsedScale))}
            step={1}
            format={signedPixels}
            defaultValue={DEFAULT_SETTINGS.collapsedWidthExtra}
            resetLabel={text.resetToDefault}
            onChange={(collapsedWidthExtra) => change({ ...settings, collapsedWidthExtra }, false)}
          />
        )}
        {!fitted && settings.collapsedWidthMode === "fixed" && (
          <SettingsSliderRow
            title={text.collapsedFixedWidth}
            hint={text.collapsedFixedWidthHint}
            value={settings.collapsedFixedWidth}
            min={MIN_COLLAPSED_FIXED_WIDTH}
            max={maxFixed}
            step={2}
            format={pixels}
            defaultValue={DEFAULT_SETTINGS.collapsedFixedWidth}
            resetLabel={text.resetToDefault}
            onChange={(collapsedFixedWidth) => change({ ...settings, collapsedFixedWidth }, false)}
          />
        )}
        {!fitted && settings.collapsedWidthMode === "strip" && (
          <SettingsSliderRow
            title={text.collapsedStripPercent}
            hint={text.collapsedStripPercentHint}
            description={settings.collapsedStripPercent >= 92 ? text.collapsedStripWideWarning : undefined}
            value={settings.collapsedStripPercent}
            min={MIN_COLLAPSED_STRIP_PERCENT}
            max={MAX_COLLAPSED_STRIP_PERCENT}
            step={1}
            format={percent}
            defaultValue={DEFAULT_SETTINGS.collapsedStripPercent}
            resetLabel={text.resetToDefault}
            onChange={(collapsedStripPercent) => change({ ...settings, collapsedStripPercent }, false)}
          />
        )}
        <SettingsRow
          title={text.collapsedHeightPreset}
          since="off"
          hint={text.collapsedHeightPresetHint}
          description={offTaskbar}
          control={
            <SettingsChoice<CollapsedHeightPreset>
              value={settings.collapsedHeightPreset}
              options={COLLAPSED_HEIGHT_PRESETS.map((value) => ({ value, label: text.collapsedHeightPresetOptions[value] }))}
              ariaLabel={text.collapsedHeightPreset}
              disabled={fitted}
              onChange={(collapsedHeightPreset) => change({ ...settings, collapsedHeightPreset }, false)}
            />
          }
        />
        <SettingsAdvanced>
          <SettingsRow
            title={text.collapsedEdgeResize}
            hint={isMacOS ? text.collapsedEdgeResizeHintMac : text.collapsedEdgeResizeHint}
            control={
              <SettingsChoice<CollapsedEdgeResize>
                value={settings.collapsedEdgeResize}
                options={COLLAPSED_EDGE_RESIZES.map((value) => ({ value, label: value === "alt" && isMacOS ? text.collapsedEdgeResizeAltMac : text.collapsedEdgeResizeOptions[value] }))}
                ariaLabel={text.collapsedEdgeResize}
                onChange={(collapsedEdgeResize) => change({ ...settings, collapsedEdgeResize })}
              />
            }
          />
          <SettingsToggleRow
            title={text.collapsedResizeBadge}
            hint={text.collapsedResizeBadgeHint}
            checked={settings.collapsedResizeBadge}
            onChange={(collapsedResizeBadge) => change({ ...settings, collapsedResizeBadge })}
          />
        </SettingsAdvanced>
      </SettingsGroup>
      <SettingsGroup title={text.expandedSizeTitle}>
        <SettingsSliderRow
          title={text.expandedScale}
          value={settings.expandedScale}
          min={0.75}
          max={1.4}
          step={0.01}
          format={scale}
          defaultValue={DEFAULT_SETTINGS.expandedScale}
          resetLabel={text.resetToDefault}
          onChange={(expandedScale) => change({ ...settings, expandedScale }, true)}
        />
        <SettingsToggleRow
          title={text.sharePageSize}
          hint={text.sharePageSizeHint}
          checked={settings.sharePageSize}
          onChange={(sharePageSize) => change({ ...settings, sharePageSize }, true)}
        />
        <SettingsSliderRow
          title={text.panelWidth}
          hint={settings.sharePageSize ? undefined : text.panelSizeHint}
          description={ownSizes > 0 ? text.ownPageSizes(ownSizes) : undefined}
          value={panel.width}
          min={MIN_PANEL_WIDTH}
          max={Math.max(panel.width, maxPanelWidthFor(settings.expandedScale))}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.panelWidth}
          resetLabel={text.resetToDefault}
          onChange={(width) => resizePanel(width, panel.height)}
        />
        <SettingsSliderRow
          title={text.maxPanelHeight}
          value={panel.height}
          min={settings.sharePageSize ? MIN_PAGE_PANEL_HEIGHT : MIN_MAX_PANEL_HEIGHT}
          max={Math.max(panel.height, maxPanelHeightFor(settings.expandedScale))}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.maxPanelHeight}
          resetLabel={text.resetToDefault}
          onChange={(height) => resizePanel(panel.width, height)}
        />
        {!settings.sharePageSize && (
          <SettingsAdvanced>
            <PageSizesRows pageSizes={settings.pageSizes} onChange={(pageSizes) => change({ ...settings, pageSizes }, true)} />
          </SettingsAdvanced>
        )}
      </SettingsGroup>
      <SettingsGroup title={text.dragTitle}>
        <SettingsToggleRow
          title={text.dragGrid}
          hint={text.dragGridHint}
          checked={settings.dragGrid}
          onChange={(dragGrid) => change({ ...settings, dragGrid })}
        />
      </SettingsGroup>
      </>
  );
}

export function CornerSettingsRows(props: LayoutSectionProps) {
  const { settings } = props;
  const text = useTranslation().settings.layout;
  const change = changeWith(props);
  const shapes = [
    { value: "squircle", label: text.cornerShapeSquircle },
    { value: "round", label: text.cornerShapeRound },
  ] as const;

  return (
      <>
        <SettingsRow
          title={text.islandCornerShape}
          control={
            <SettingsChoice<IslandCornerShape>
              value={settings.islandCornerShape}
              options={shapes}
              ariaLabel={text.islandCornerShape}
              onChange={(islandCornerShape) => change({ ...settings, islandCornerShape }, true)}
            />
          }
        />
        <SettingsSliderRow
          title={text.islandCornerRadius}
          value={settings.islandCornerRadius}
          min={MIN_ISLAND_CORNER_RADIUS}
          max={MAX_ISLAND_CORNER_RADIUS}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.islandCornerRadius}
          resetLabel={text.resetToDefault}
          onChange={(islandCornerRadius) => change({ ...settings, islandCornerRadius }, true)}
        />
        <SettingsSliderRow
          title={text.topFilletRadius}
          value={settings.topFilletRadius}
          min={MIN_TOP_FILLET_RADIUS}
          max={MAX_TOP_FILLET_RADIUS}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.topFilletRadius}
          resetLabel={text.resetToDefault}
          onChange={(topFilletRadius) => change({ ...settings, topFilletRadius })}
        />
      </>
  );
}
