import { BatteryMedium } from "lucide-react";
import { SettingsIconTitle } from "../../components/settings/SettingsIconTitle";
import { SettingsSliderRow } from "../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { arrangeCollapsedItems, isCollapsedItemHidden, setCollapsedItemHidden } from "../../lib/settings/collapsedItems";
import { addPanelItem, fuyuPanel, fuyuPanels, removePanelItem, type WidgetSizesOf } from "../../lib/settings/customPanels";
import {
  DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  PERIPHERAL_LOW_BATTERY_THRESHOLD_STEP,
} from "../../lib/settings/peripheralBatterySettings";
import type { IslandSettings } from "../../lib/settings/types";
import { useCollapsedPlacements } from "../../lib/settings/useCollapsedPlacements";
import { useCustomPanels } from "../../lib/settings/useCustomPanels";
import { isMacOS } from "../../lib/platform";
import { PERIPHERAL_BATTERY_ITEM } from "./plugin/islandState";
import { PERIPHERAL_BATTERY_WIDGET } from "./plugin/widgets";

const WIDGET = PERIPHERAL_BATTERY_WIDGET.id;

export function PeripheralBatteryRows({
  settings,
  onSettingsChange,
  widgetSizesOf,
}: {
  settings: IslandSettings;
  onSettingsChange?: (settings: IslandSettings) => void;
  widgetSizesOf?: WidgetSizesOf;
}) {
  const t = useTranslation().settings;
  const text = t.deviceAlerts;
  const { panels, save: savePanels } = useCustomPanels();
  const { placements, save: savePlacements } = useCollapsedPlacements();
  const panel = fuyuPanel(panels, widgetSizesOf);
  const onPanel = panel.items.some((item) => item.widget === WIDGET);
  const onBar = !isCollapsedItemHidden(placements, PERIPHERAL_BATTERY_ITEM);

  const setPanel = (on: boolean) => savePanels(fuyuPanels(on ? addPanelItem(panel, WIDGET, "s") : removePanelItem(panel, WIDGET)));
  const setBar = (on: boolean) => savePlacements(setCollapsedItemHidden(arrangeCollapsedItems([PERIPHERAL_BATTERY_ITEM], placements), PERIPHERAL_BATTERY_ITEM, !on));

  return (
    <>
      <SettingsToggleRow
        since="0.3.15-beta.2"
        title={<SettingsIconTitle icon={<BatteryMedium size={15} strokeWidth={1.9} />}>{text.peripherals}</SettingsIconTitle>}
        hint={isMacOS ? text.peripheralsHintMac : text.peripheralsHint}
        checked={onPanel}
        onChange={setPanel}
      />
      <SettingsToggleRow title={text.peripheralsBar} hint={text.peripheralsBarHint} checked={onBar} indent onChange={setBar} />
      <SettingsToggleRow
        title={text.lowBatteryAlert}
        hint={text.lowBatteryAlertHint}
        checked={settings.peripheralLowBatteryAlert}
        indent
        since="0.3.16-beta.12"
        onChange={(peripheralLowBatteryAlert) => onSettingsChange?.({ ...settings, peripheralLowBatteryAlert })}
      />
      {settings.peripheralLowBatteryAlert && (
        <SettingsSliderRow
          title={text.lowBatteryThreshold}
          hint={text.lowBatteryThresholdHint}
          value={settings.peripheralLowBatteryThreshold}
          min={MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD}
          max={MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD}
          step={PERIPHERAL_LOW_BATTERY_THRESHOLD_STEP}
          defaultValue={DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD}
          resetLabel={t.layout.resetToDefault}
          format={(value) => `${value}%`}
          indent
          onChange={(peripheralLowBatteryThreshold) => onSettingsChange?.({ ...settings, peripheralLowBatteryThreshold })}
        />
      )}
    </>
  );
}
