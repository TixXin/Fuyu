export const DEFAULT_PERIPHERAL_LOW_BATTERY_ALERT = true;
export const DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD = 20;
export const MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD = 5;
export const MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD = 50;
export const PERIPHERAL_LOW_BATTERY_THRESHOLD_STEP = 5;
export const PERIPHERAL_LOW_BATTERY_HYSTERESIS = 10;

export type PeripheralBatterySettingValues = {
  peripheralLowBatteryAlert: boolean;
  peripheralLowBatteryThreshold: number;
};

export const DEFAULT_PERIPHERAL_BATTERY_SETTINGS: PeripheralBatterySettingValues = {
  peripheralLowBatteryAlert: DEFAULT_PERIPHERAL_LOW_BATTERY_ALERT,
  peripheralLowBatteryThreshold: DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD,
};

export function normalizePeripheralLowBatteryThreshold(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD;
  }
  const clamped = Math.min(
    MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD,
    Math.max(MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD, value),
  );
  return (
    Math.round(clamped / PERIPHERAL_LOW_BATTERY_THRESHOLD_STEP) *
    PERIPHERAL_LOW_BATTERY_THRESHOLD_STEP
  );
}

export function normalizePeripheralBatterySettings(
  settings: Partial<Record<keyof PeripheralBatterySettingValues, unknown>> | null | undefined,
): PeripheralBatterySettingValues {
  return {
    peripheralLowBatteryAlert:
      typeof settings?.peripheralLowBatteryAlert === "boolean"
        ? settings.peripheralLowBatteryAlert
        : DEFAULT_PERIPHERAL_BATTERY_SETTINGS.peripheralLowBatteryAlert,
    peripheralLowBatteryThreshold: normalizePeripheralLowBatteryThreshold(
      settings?.peripheralLowBatteryThreshold,
    ),
  };
}
