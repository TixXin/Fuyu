import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { COLLAPSED_EDGE_RESIZES, DEFAULT_SETTINGS, MAX_ISLAND_CORNER_RADIUS, MAX_TOP_FILLET_RADIUS, MIN_COLLAPSED_WIDTH_EXTRA, MIN_ISLAND_CORNER_RADIUS, MIN_MAX_PANEL_HEIGHT, MIN_PANEL_WIDTH, MIN_TOP_FILLET_RADIUS } from "../../../lib/settings/settings";
import { maxPanelHeightFor, maxPanelWidthFor } from "../../../lib/settings/panelRoom";
import { maxCollapsedWidthExtra } from "../../island/layout";
import type { CollapsedEdgeResize, IslandCornerShape, IslandForm, IslandSettings } from "../../../lib/settings/types";
import { PageSizesRows } from "./PageSizesRows";
import { useIslandDockEdge } from "./useIslandDockEdge";

const FORMS = ["top", "pill", "notch"] as const satisfies readonly IslandForm[];
const MAC_FORMS = ["auto", ...FORMS] as const satisfies readonly IslandForm[];
const scale = (value: number) => `${value.toFixed(2)}x`;
const pixels = (value: number) => `${Math.round(value)} px`;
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
  const text = useTranslation().settings.layout;
  const change = changeWith(props);

  return (
      <>
      <IslandFormGroup {...props} />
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
        <SettingsSliderRow
          title={text.collapsedWidthExtra}
          description={text.collapsedWidthHint}
          value={settings.collapsedWidthExtra}
          min={MIN_COLLAPSED_WIDTH_EXTRA}
          max={Math.max(settings.collapsedWidthExtra, maxCollapsedWidthExtra(settings.collapsedScale))}
          step={1}
          format={signedPixels}
          defaultValue={DEFAULT_SETTINGS.collapsedWidthExtra}
          resetLabel={text.resetToDefault}
          onChange={(collapsedWidthExtra) => change({ ...settings, collapsedWidthExtra }, false)}
        />
        <SettingsRow
          title={text.collapsedEdgeResize}
          description={isMacOS ? text.collapsedEdgeResizeHintMac : text.collapsedEdgeResizeHint}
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
          description={text.collapsedResizeBadgeHint}
          checked={settings.collapsedResizeBadge}
          onChange={(collapsedResizeBadge) => change({ ...settings, collapsedResizeBadge })}
        />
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
        <SettingsSliderRow
          title={text.panelWidth}
          description={text.panelSizeHint}
          value={settings.panelWidth}
          min={MIN_PANEL_WIDTH}
          max={Math.max(settings.panelWidth, maxPanelWidthFor(settings.expandedScale))}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.panelWidth}
          resetLabel={text.resetToDefault}
          onChange={(panelWidth) => change({ ...settings, panelWidth }, true)}
        />
        <SettingsSliderRow
          title={text.maxPanelHeight}
          value={settings.maxPanelHeight}
          min={MIN_MAX_PANEL_HEIGHT}
          max={Math.max(settings.maxPanelHeight, maxPanelHeightFor(settings.expandedScale))}
          step={1}
          format={pixels}
          defaultValue={DEFAULT_SETTINGS.maxPanelHeight}
          resetLabel={text.resetToDefault}
          onChange={(maxPanelHeight) => change({ ...settings, maxPanelHeight }, true)}
        />
        <PageSizesRows pageSizes={settings.pageSizes} onChange={(pageSizes) => change({ ...settings, pageSizes }, true)} />
      </SettingsGroup>
      <SettingsGroup title={text.dragTitle}>
        <SettingsToggleRow
          title={text.dragGrid}
          description={text.dragGridHint}
          checked={settings.dragGrid}
          onChange={(dragGrid) => change({ ...settings, dragGrid })}
        />
      </SettingsGroup>
      </>
  );
}

function IslandFormGroup({ settings, onSettingsChange }: LayoutSectionProps) {
  const text = useTranslation().settings.layout;
  const edge = useIslandDockEdge() ?? "top";
  const offTop = edge !== "top";
  const forms = (isMacOS ? MAC_FORMS : FORMS).map((value) => ({ value, label: text.formOptions[value] }));

  return (
    <SettingsGroup title={text.formTitle}>
      <SettingsRow
        title={text.form}
        description={offTop ? text.formOffTopHint : isMacOS ? text.formHintMac : text.formHint}
        control={
          <SettingsChoice<IslandForm>
            value={settings.islandForm}
            options={forms}
            ariaLabel={text.form}
            disabled={offTop}
            onChange={(islandForm) => onSettingsChange({ ...settings, islandForm })}
          />
        }
      />
    </SettingsGroup>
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
