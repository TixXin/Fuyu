import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { useFlash } from "../../../components/settings/useFlash";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { PositionDiagram } from "./PositionDiagram";
import { useIslandDock } from "./useIslandDock";
import { useIslandTopInset } from "../useIslandTopInset";
import { DEFAULT_SETTINGS } from "../../../lib/settings/settings";
import type { IslandMonitor, IslandSettings, MenuBarPlacement } from "../../../lib/settings/types";
import type { SettingsPageProps } from "../slots/categorySlot";

export function PositionSettingsSection({
  settings,
  onSettingsChange,
  onResetPosition,
  onOpenRow,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onResetPosition: () => void;
  onOpenRow?: SettingsPageProps["onOpenRow"];
}) {
  const t = useTranslation();
  const [done, flash] = useFlash<true>();
  const monitorOptions = (["primary", "cursor", "foreground"] as const).map((value) => ({ value, label: t.settings.position.monitorOptions[value] }));
  const { target: dockEdge, onTaskbar } = useIslandDock();
  const topInset = useIslandTopInset();
  const showTopBar = isMacOS || topInset;
  const topBarTitle = isMacOS ? t.settings.position.menuBar : t.settings.position.topBar;
  const topBarLabels = isMacOS ? t.settings.position.menuBarOptions : t.settings.position.topBarOptions;
  const menuBarOptions = (["notch", "below"] as const).map((value) => ({ value, label: topBarLabels[value] }));

  return (
    <SettingsGroup title={t.settings.position.title} hint={`${t.settings.position.moveHint} ${t.settings.position.monitorHint}`}>
      <div className="position-layout">
        <PositionDiagram monitor={settings.islandMonitor} edge={dockEdge} marginY={settings.marginY} menuBar={showTopBar ? settings.menuBarPlacement : null} />
        <div className="position-layout__rows">
      <SettingsRow
        searchable={false}
        title={t.settings.position.edge}
        control={
          <SettingsLinkButton onClick={() => onOpenRow?.("islandLayout", t.settings.position.edge)}>
            {`${t.settings.position.edgeOptions[dockEdge]} · ${t.settings.collapsedItems.adjust} ›`}
          </SettingsLinkButton>
        }
      />
      <SettingsRow
        title={t.settings.position.monitor}
        control={
          <SettingsChoice<IslandMonitor>
            value={settings.islandMonitor}
            options={monitorOptions}
            ariaLabel={t.settings.position.monitor}
            onChange={(islandMonitor) => onSettingsChange({ ...settings, islandMonitor })}
          />
        }
      />
      {showTopBar && (
        <SettingsRow
          title={topBarTitle}
          since="off"
          control={
            <SettingsChoice<MenuBarPlacement>
              value={settings.menuBarPlacement}
              options={menuBarOptions}
              ariaLabel={topBarTitle}
              onChange={(menuBarPlacement) => onSettingsChange({ ...settings, menuBarPlacement })}
            />
          }
        />
      )}
      <SettingsSliderRow
        title={t.settings.layout.marginY}
        description={onTaskbar ? t.settings.position.notOnTaskbar : undefined}
        value={settings.marginY}
        min={0}
        max={160}
        step={1}
        format={(value) => `${Math.round(value)} px`}
        defaultValue={DEFAULT_SETTINGS.marginY}
        resetLabel={t.settings.layout.resetToDefault}
        onChange={(marginY) => onSettingsChange({ ...settings, marginY })}
      />
      <SettingsRow
        title={t.settings.position.resetRow}
        control={
          <SettingsLinkButton onClick={() => { onResetPosition(); flash(true); }}>
            <span role="status">{done ? t.settings.position.resetDone : t.settings.position.reset}</span>
          </SettingsLinkButton>
        }
      />
        </div>
      </div>
    </SettingsGroup>
  );
}
