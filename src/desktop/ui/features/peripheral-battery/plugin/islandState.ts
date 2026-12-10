import { DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD } from "../../../lib/settings/peripheralBatterySettings.ts";
import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { PeripheralLowBatteryAlert } from "../lowBatteryMonitor.ts";

export const PERIPHERAL_BATTERY_ITEM = "peripheral-battery";
export const PERIPHERAL_BATTERY_HINT = "peripheral-battery.chip";
export const PERIPHERAL_BATTERY_ALERT_ID = "peripheral-battery-low";

export const peripheralLowBatteryAlertState = createRunnerStore<PeripheralLowBatteryAlert | null>(null);
export const peripheralBatteryThresholdState = createRunnerStore<number>(DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD);
