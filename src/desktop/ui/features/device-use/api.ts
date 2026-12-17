import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DeviceKind } from "../../lib/system-permissions/api.ts";

export type { DeviceKind };

export type DeviceUse = Record<DeviceKind, string[]>;

export const DEVICE_USE_CHANGED_EVENT = "device-use-changed";

export function getDeviceUse() {
  return invoke<DeviceUse>("get_device_use");
}

export function watchDeviceUse() {
  return invoke<void>("watch_device_use");
}

export function unwatchDeviceUse() {
  return invoke<void>("unwatch_device_use");
}

export function listenDeviceUseChanged(onChange: (deviceUse: DeviceUse) => void) {
  return listen<DeviceUse>(DEVICE_USE_CHANGED_EVENT, (event) => onChange(event.payload));
}
