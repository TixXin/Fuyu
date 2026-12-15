import { BatteryLow } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { defineSlot, type IslandAlertMeta, type IslandCollapsedMeta } from "../../plugin-kernel/slots";
import { PERIPHERAL_BATTERY_CHIP_WIDTH, PeripheralBatteryChip } from "../PeripheralBatteryChip";
import {
  PERIPHERAL_BATTERY_ALERT_ID,
  PERIPHERAL_BATTERY_HINT,
  PERIPHERAL_BATTERY_ITEM,
  peripheralLowBatteryAlertState,
} from "./islandState";
import { OWNER } from "./owner.ts";

type GaugeContext = { hints: ReadonlySet<string> };

const gaugeSlot = defineSlot<GaugeContext, IslandCollapsedMeta<GaugeContext>>("island.collapsed/v1");
const alertSlot = defineSlot<object, IslandAlertMeta<object>>("island.alert/v1");

gaugeSlot.add({
  id: PERIPHERAL_BATTERY_ITEM,
  order: 75,
  group: "gauges",
  width: PERIPHERAL_BATTERY_CHIP_WIDTH,
  hideable: true,
  label: (t) => t.islandWidgets.widgets.peripherals,
  shown: ({ hints }) => hints.has(PERIPHERAL_BATTERY_HINT),
  component: PeripheralBatteryChip,
}, OWNER);

function LowBatteryLeading() {
  const alert = peripheralLowBatteryAlertState.use();
  if (!alert) return null;
  return (
    <span className="notch-alert__icon peripheral-battery-alert" aria-hidden="true">
      <BatteryLow className="peripheral-battery-alert__icon" size={16} strokeWidth={2.2} />
    </span>
  );
}

function LowBatteryTrailing() {
  const text = useTranslation().island.deviceAlert;
  const alert = peripheralLowBatteryAlertState.use();
  if (!alert) return null;
  const label = `${text.batteryLow(alert.name)}, ${text.battery(alert.battery)}`;
  return (
    <span className="notch-alert__value peripheral-battery-alert" role="status" aria-label={label}>
      <span className="peripheral-battery-alert__battery" aria-hidden="true">{alert.battery}%</span>
    </span>
  );
}

function LowBatteryPopup() {
  const text = useTranslation().island.deviceAlert;
  const alert = peripheralLowBatteryAlertState.use();
  if (!alert) return null;
  const message = text.batteryLow(alert.name);
  const label = `${message}, ${text.battery(alert.battery)}`;
  return (
    <span className="peripheral-battery-alert" role="status" aria-label={label}>
      <BatteryLow className="peripheral-battery-alert__icon" size={16} strokeWidth={2.2} aria-hidden="true" />
      <span className="peripheral-battery-alert__text" aria-hidden="true">{message}</span>
      <span className="peripheral-battery-alert__battery" aria-hidden="true">{alert.battery}%</span>
    </span>
  );
}

alertSlot.add({
  id: PERIPHERAL_BATTERY_ALERT_ID,
  order: 12,
  component: LowBatteryLeading,
  trailing: LowBatteryTrailing,
  popup: LowBatteryPopup,
}, OWNER);
