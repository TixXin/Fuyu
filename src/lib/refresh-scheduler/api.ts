import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { PowerMode } from "../settings/types";

export const SYSTEM_LOW_POWER_EVENT = "system-low-power-changed";

type LowPowerPayload = {
  lowPower?: boolean;
};

export function getSystemLowPowerMode(): Promise<boolean> {
  return invoke<boolean>("get_system_low_power_mode");
}

export function setPowerRuntimeState(mode: PowerMode, active: boolean): Promise<void> {
  return invoke<void>("set_power_runtime_state", { mode, active });
}

export function listenSystemLowPowerMode(onChange: (lowPower: boolean) => void): Promise<UnlistenFn> {
  return listen<LowPowerPayload>(SYSTEM_LOW_POWER_EVENT, (event) => {
    onChange(event.payload?.lowPower === true);
  });
}
