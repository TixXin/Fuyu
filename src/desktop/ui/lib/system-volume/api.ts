import { invoke } from "@tauri-apps/api/core";

export type SystemLevels = { volume: number | null; muted: boolean; brightness: number | null; brightnessSettable: boolean };

export function getSystemLevels() {
  return invoke<SystemLevels>("get_system_levels");
}

export function setSystemVolume(level: number, from?: number) {
  return invoke<void>("set_system_volume", from === undefined ? { level } : { level, from });
}
