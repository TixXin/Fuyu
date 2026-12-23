import { BatteryCharging, BatteryFull, Plug } from "lucide-react";
import type { BatteryStats } from "./api";
import { batteryStateOf } from "./batteryPrefs";

export function batteryIcon(battery: BatteryStats | null) {
  const state = battery ? batteryStateOf(battery) : "onBattery";
  if (state === "onBattery") return BatteryFull;
  return state === "charging" ? BatteryCharging : Plug;
}
