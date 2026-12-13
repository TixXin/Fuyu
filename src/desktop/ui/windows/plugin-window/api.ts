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
