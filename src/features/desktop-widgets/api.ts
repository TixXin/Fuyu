import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DesktopMonitorInfo,
  DesktopWidgetRect,
  DesktopWidgetsStatus,
  DesktopWidgetsVisibility,
} from "./types";

export const DESKTOP_WIDGETS_VISIBILITY_EVENT = "desktop-widgets-visibility";

export function setDesktopWidgetsEnabled(
  enabled: boolean,
  monitorKey: string | null,
): Promise<DesktopWidgetsStatus> {
  return invoke<DesktopWidgetsStatus>("set_desktop_widgets_enabled", { enabled, monitorKey });
}

export function getDesktopWidgetsStatus(): Promise<DesktopWidgetsStatus> {
  return invoke<DesktopWidgetsStatus>("get_desktop_widgets_status");
}

export function listDesktopWidgetMonitors(): Promise<DesktopMonitorInfo[]> {
  return invoke<DesktopMonitorInfo[]>("list_desktop_widget_monitors");
}

export function setDesktopWidgetRects(rects: readonly DesktopWidgetRect[]): Promise<void> {
  return invoke("set_desktop_widget_rects", { rects });
}

export function setDesktopWidgetsInteractive(interactive: boolean): Promise<void> {
  return invoke("set_desktop_widgets_interactive", { interactive });
}

export function openDesktopWidgetIslandPage(page: string): Promise<void> {
  return invoke("open_desktop_widget_island_page", { page });
}

export function listenDesktopWidgetsVisibility(
  handler: (payload: DesktopWidgetsVisibility) => void,
): Promise<UnlistenFn> {
  return listen<DesktopWidgetsVisibility>(DESKTOP_WIDGETS_VISIBILITY_EVENT, ({ payload }) => handler(payload));
}
