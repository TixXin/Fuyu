import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { DEFAULT_SIDE_DOCKS, SIDE_DOCK_LIMITS, type SideDocksSettings } from "../../../lib/settings/sideDocks";

type NumberKey = "hoverDelayMs" | "leaveDelayMs" | "drawerWidth" | "drawerHeight" | "gap" | "handleWidth" | "handleHeight" | "handleOpacity";

export function SideDockAdvancedRows({ sideDocks, patch }: { sideDocks: SideDocksSettings; patch: (partial: Partial<SideDocksSettings>) => void }) {
  const { fine, look } = useTranslation().settings.islandPages.sideDocks;
  const threeStage = sideDocks.stages === 3;
  const slider = (key: NumberKey, title: string, step: number, unit: string) => (
    <SettingsSliderRow
      key={key}
      title={title}
      value={sideDocks[key]}
      min={SIDE_DOCK_LIMITS[key][0]}
      max={SIDE_DOCK_LIMITS[key][1]}
      step={step}
      format={(value) => `${value}${unit}`}
      defaultValue={DEFAULT_SIDE_DOCKS[key]}
      resetLabel={look.reset(title)}
      onChange={(value) => patch({ [key]: value })}
    />
  );

  return (
    <>
      <SettingsRow
        title={fine.trigger}
        control={(
          <SettingsChoice
            value={sideDocks.trigger}
            ariaLabel={fine.trigger}
            options={[{ value: "hover", label: fine.hover }, { value: "click", label: fine.click }]}
            onChange={(trigger) => patch({ trigger })}
          />
        )}
      />
      {sideDocks.trigger === "hover" ? slider("hoverDelayMs", fine.hoverDelay, 20, " ms") : null}
      {sideDocks.trigger === "hover" ? slider("leaveDelayMs", fine.leaveDelay, 30, " ms") : null}
      <SettingsToggleRow title={fine.dragDropShelf} checked={sideDocks.dragDropShelf} onChange={(dragDropShelf) => patch({ dragDropShelf })} />
      <SettingsToggleRow title={fine.hideInFullscreen} checked={sideDocks.hideInFullscreen} onChange={(hideInFullscreen) => patch({ hideInFullscreen })} />
      <SettingsRow
        title={fine.density}
        control={(
          <SettingsChoice
            value={sideDocks.density}
            ariaLabel={fine.density}
            options={[{ value: "cozy", label: fine.cozy }, { value: "compact", label: fine.compact }]}
            onChange={(density) => patch({ density })}
          />
        )}
      />
      {threeStage ? (
        <SettingsRow
          title={fine.stripStyle}
          control={(
            <SettingsChoice
              value={sideDocks.stripStyle}
              ariaLabel={fine.stripStyle}
              options={[{ value: "label", label: fine.stripLabel }, { value: "icon", label: fine.stripIcon }]}
              onChange={(stripStyle) => patch({ stripStyle })}
            />
          )}
        />
      ) : null}
      {slider("drawerWidth", fine.drawerWidth, 10, " px")}
      {slider("drawerHeight", fine.drawerHeight, 10, " px")}
      {threeStage ? slider("gap", fine.gap, 2, " px") : null}
      {slider("handleWidth", fine.handleWidth, 1, " px")}
      {slider("handleHeight", fine.handleHeight, 4, " px")}
      {slider("handleOpacity", fine.handleOpacity, 5, "%")}
      <SettingsToggleRow title={fine.handleDot} checked={sideDocks.handleDot} onChange={(handleDot) => patch({ handleDot })} />
    </>
  );
}
