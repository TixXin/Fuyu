import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsChoiceCards } from "../../../components/settings/SettingsChoiceCards";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { useTranslation } from "../../../i18n";
import type { IslandPagesLayout } from "../../../lib/settings/islandPages";
import { DEFAULT_SIDE_DOCKS, SIDE_DOCK_LIMITS, type SideDocksSettings } from "../../../lib/settings/sideDocks";
import { SideDockAdvancedRows } from "./SideDockAdvancedRows";
import { SideDockMonitorStage } from "./SideDockMonitorStage";
import { SideDockSpatialBoard } from "./SideDockSpatialBoard";
import type { IslandPageRow } from "./useIslandPageRows";
import "./SideDockSettings.css";

type SideDockSettingsSectionProps = {
  rows: readonly IslandPageRow[];
  layout: IslandPagesLayout;
  save: (next: IslandPagesLayout) => void;
  sideDocks: SideDocksSettings;
  saveSideDocks: (next: SideDocksSettings) => void;
};

const MODE_ART = {
  auto: (
    <span className="sd-art">
      <span className="sd-art__panel"><i /><i /></span>
      <span className="sd-art__strip"><i /><i /><i /></span>
    </span>
  ),
  hover: (
    <span className="sd-art">
      <span className="sd-art__panel sd-art__panel--later"><i /></span>
      <span className="sd-art__strip"><i /><i /><i /></span>
    </span>
  ),
  direct: (
    <span className="sd-art">
      <span className="sd-art__panel sd-art__panel--edge"><i /><i /></span>
    </span>
  ),
};

export function SideDockSettingsSection({ rows, layout, save, sideDocks, saveSideDocks }: SideDockSettingsSectionProps) {
  const text = useTranslation().settings.islandPages.sideDocks;
  const { look, fine, mode } = text;
  const patch = (partial: Partial<SideDocksSettings>) => saveSideDocks({ ...sideDocks, ...partial });
  const modeKey = sideDocks.stages === 2 ? "direct" : sideDocks.autoDrawer === "hover-item" ? "hover" : "auto";
  const nav = sideDocks.headerStyle;

  return (
    <>
      <SideDockSpatialBoard rows={rows} layout={layout} saveLayout={save} sideDocks={sideDocks} saveSideDocks={saveSideDocks} />
      <SideDockMonitorStage sideDocks={sideDocks} saveSideDocks={saveSideDocks} />

      <SettingsGroup title={mode.title}>
        <SettingsChoiceCards
          value={modeKey}
          ariaLabel={mode.title}
          columns={3}
          options={[
            { value: "auto", label: mode.threeAuto, hint: mode.threeAutoDesc, art: MODE_ART.auto },
            { value: "hover", label: mode.threeHover, hint: mode.threeHoverDesc, art: MODE_ART.hover },
            { value: "direct", label: mode.twoDirect, hint: mode.twoDirectDesc, art: MODE_ART.direct },
          ]}
          onChange={(next) => patch({ stages: next === "direct" ? 2 : 3, autoDrawer: next === "hover" ? "hover-item" : "auto" })}
        />
      </SettingsGroup>

      <SettingsGroup title={look.title}>
        <SettingsRow
          title={look.nav}
          hint={look.navHint}
          control={(
            <SettingsSelect
              value={nav}
              ariaLabel={look.nav}
              options={[
                { value: "full", label: look.navFull },
                { value: "minimal", label: look.navMinimal },
                { value: "icons", label: look.navIcons },
              ]}
              onChange={(headerStyle) => patch({ headerStyle, stripStyle: headerStyle === "minimal" ? "icon" : "label" })}
            />
          )}
        />
        <SettingsSliderRow
          title={look.radius}
          value={sideDocks.outerRadius}
          min={SIDE_DOCK_LIMITS.outerRadius[0]}
          max={SIDE_DOCK_LIMITS.outerRadius[1]}
          step={1}
          format={(value) => `${value} px`}
          defaultValue={DEFAULT_SIDE_DOCKS.outerRadius}
          resetLabel={look.reset(look.radius)}
          onChange={(outerRadius) => patch({ outerRadius })}
        />
        <SettingsRow
          title={look.appearance}
          hint={look.appearanceHint}
          control={(
            <SettingsChoice
              value={sideDocks.appearance}
              ariaLabel={look.appearance}
              options={[{ value: "follow", label: look.follow }, { value: "custom", label: look.custom }]}
              onChange={(appearance) => patch({ appearance })}
            />
          )}
        />
        {sideDocks.appearance === "custom" ? (
          <SettingsRow
            title={fine.theme}
            indent
            control={(
              <SettingsChoice
                value={sideDocks.theme}
                ariaLabel={fine.theme}
                options={[{ value: "dark", label: fine.dark }, { value: "light", label: fine.light }]}
                onChange={(theme) => patch({ theme })}
              />
            )}
          />
        ) : null}
        {sideDocks.appearance === "custom" ? (
          <SettingsRow
            title={fine.material}
            indent
            control={(
              <SettingsChoice
                value={sideDocks.material}
                ariaLabel={fine.material}
                options={[{ value: "glass", label: fine.glass }, { value: "solid", label: fine.solid }]}
                onChange={(material) => patch({ material })}
              />
            )}
          />
        ) : null}
        {sideDocks.appearance === "custom" && sideDocks.material === "glass" ? (
          <SettingsSliderRow
            title={look.glassOpacity}
            indent
            value={sideDocks.surfaceOpacity}
            min={SIDE_DOCK_LIMITS.surfaceOpacity[0]}
            max={SIDE_DOCK_LIMITS.surfaceOpacity[1]}
            step={5}
            format={(value) => `${value}%`}
            onChange={(surfaceOpacity) => patch({ surfaceOpacity })}
          />
        ) : null}
        <SettingsAdvanced>
          <SideDockAdvancedRows sideDocks={sideDocks} patch={patch} />
        </SettingsAdvanced>
      </SettingsGroup>
    </>
  );
}
