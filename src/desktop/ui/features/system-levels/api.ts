import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type LevelChange =
  | { kind: "volume"; level: number; muted: boolean }
  | { kind: "brightness"; level: number };

export function listenLevelChanges(onChange: (change: LevelChange) => void) {
  return listen<LevelChange>("system-level-changed", (event) => onChange(event.payload));
}

export { getSystemLevels, setSystemVolume, type SystemLevels } from "../../lib/system-volume/api";

export function setSystemBrightness(level: number) {
  return invoke<void>("set_system_brightness", { level });
}

export function setHideNativeOsd(enabled: boolean) {
  return invoke<void>("set_hide_native_osd", { enabled });
}
