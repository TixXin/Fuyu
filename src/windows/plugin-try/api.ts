import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type TryTheme = "dark" | "light";

const PLUGIN_TRY_WINDOW_CLOSED_EVENT = "plugin-try-window-closed";

export function openPluginTryWindow(id: string, theme: TryTheme, title: string): Promise<string> {
  return invoke<string>("open_plugin_try_window", { id, theme, title });
}

export function closePluginTryWindow(): Promise<void> {
  return invoke<void>("close_plugin_try_window");
}

export function listenPluginTryWindowClosed(onClosed: (label: string) => void): Promise<UnlistenFn> {
  return listen<string>(PLUGIN_TRY_WINDOW_CLOSED_EVENT, (event) => onClosed(event.payload));
}
