import { Headphones, Keyboard, Mouse, Speaker, Touchpad, type LucideIcon } from "lucide-react";
import { DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD } from "../../lib/settings/peripheralBatterySettings.ts";
import type { BatteryDeviceKind, PeripheralBattery } from "./api";

export const STALE_BATTERY_MINUTES = 60;
export const LOW_PERIPHERAL_BATTERY = DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD;

const ICONS: Record<BatteryDeviceKind, LucideIcon> = {
  headphones: Headphones,
  headset: Headphones,
  speaker: Speaker,
  mouse: Mouse,
  keyboard: Keyboard,
  trackpad: Touchpad,
};

export function batteryIcon(kind: BatteryDeviceKind): LucideIcon {
  const icon: LucideIcon | undefined = ICONS[kind];
  return icon ?? Headphones;
}

export function lowestBattery(list: readonly PeripheralBattery[]): PeripheralBattery | null {
  let lowest: PeripheralBattery | null = null;
  for (const item of list) {
    if ((item.lastSeenMinutes ?? 0) >= STALE_BATTERY_MINUTES) continue;
    if (!lowest || item.battery < lowest.battery) lowest = item;
  }
  return lowest;
}

export function isLowBattery(level: number, threshold = LOW_PERIPHERAL_BATTERY) {
  return level <= threshold;
}
