import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const CHROME_UPDATED_EVENT = "plugin-window-chrome-updated";

export interface PluginWindowChromePayload {
  frameless?: boolean;
  opacity?: number;
}

export function listenPluginWindowChrome(onUpdate: (payload: PluginWindowChromePayload) => void): Promise<() => void> {
  return listen<PluginWindowChromePayload>(CHROME_UPDATED_EVENT, (event) => {
    onUpdate(event.payload ?? {});
  });
}

export interface WaitingArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

export function setPluginWindowWaiting(area: WaitingArea | null): Promise<void> {
  return invoke<void>("set_plugin_window_waiting", { area });
}

export function closePluginWindow(): Promise<void> {
  return invoke<void>("close_plugin_window");
}
