import { batteryIcon, isLowBattery, lowestBattery } from "./batteryLook";
import { usePeripheralBatteries } from "./batteryStore";
import { peripheralBatteryThresholdState } from "./plugin/islandState";
import { useBatteryLabel } from "./useBatteryLabel";
import "./peripheralBattery.css";

export const PERIPHERAL_BATTERY_CHIP_WIDTH = 50;

export function PeripheralBatteryChip() {
  const describe = useBatteryLabel();
  const lowest = lowestBattery(usePeripheralBatteries().list);
  const threshold = peripheralBatteryThresholdState.use();
  if (!lowest) return null;
  const Icon = batteryIcon(lowest.kind);
  const { label } = describe(lowest);
  return (
    <span className="peripheral-battery-chip" role="img" aria-label={label} title={label} data-low={isLowBattery(lowest.battery, threshold) || undefined}>
      <Icon size={11} strokeWidth={2.4} aria-hidden="true" />
      <span className="peripheral-battery-chip__level">{lowest.battery}%</span>
    </span>
  );
}
