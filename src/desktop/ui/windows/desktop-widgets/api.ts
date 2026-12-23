import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  DESKTOP_WIDGETS_FRAME_EVENT,
  DESKTOP_WIDGETS_VISIBILITY_EVENT,
  listDesktopWidgetMonitors,
  listenDesktopWidgetsMonitors,
} from "../../features/desktop-widgets/api";
import type {
  DesktopMediaGrantInfo,
  DesktopWidgetRect,
  DesktopWidgetsVisibility,
} from "../../features/desktop-widgets/types";
import { isMacOS } from "../../lib/platform";
import type { CanvasFrame } from "./canvasFrame";
import type { DesktopCursorTarget } from "./dragCoords";

export { listDesktopWidgetMonitors, listenDesktopWidgetsMonitors };

export function setDesktopWidgetRects(rects: readonly DesktopWidgetRect[]): Promise<void> {
  return invoke("set_desktop_widget_rects", { rects });
}

export function getDesktopWidgetFrame(): Promise<unknown> {
  return invoke("get_desktop_widget_frame");
}

export function getDesktopWidgetCursorTarget(): Promise<DesktopCursorTarget | null> {
  return invoke<DesktopCursorTarget | null>("get_desktop_widget_cursor_target");
}

export function setDesktopWidgetFrame(frame: CanvasFrame): Promise<unknown> {
  return invoke("set_desktop_widget_frame", { frame });
}

export function listenDesktopWidgetsFrame(handler: (payload: unknown) => void): Promise<UnlistenFn> {
  return listen<unknown>(DESKTOP_WIDGETS_FRAME_EVENT, ({ payload }) => handler(payload));
}

export function setDesktopWidgetsInteractive(interactive: boolean): Promise<void> {
  return invoke("set_desktop_widgets_interactive", { interactive });
}

export function openDesktopWidgetIslandPage(page: string): Promise<void> {
  return invoke("open_desktop_widget_island_page", { page });
}

export function closeWidgetPluginWindows(instanceId: string | null): Promise<number> {
  return invoke<number>("close_widget_plugin_windows", { instanceId });
}

export function pickDesktopWidgetMedia(mode: "file" | "folder"): Promise<DesktopMediaGrantInfo | null> {
  return invoke<DesktopMediaGrantInfo | null>("pick_desktop_widget_media", { mode });
}

export function listDesktopWidgetMedia(grantId: string): Promise<DesktopMediaGrantInfo> {
  return invoke<DesktopMediaGrantInfo>("list_desktop_widget_media", { grantId });
}

export function removeDesktopWidgetMedia(grantId: string): Promise<boolean> {
  return invoke<boolean>("remove_desktop_widget_media", { grantId });
}

export function desktopMediaUrl(relativePath: string): string {
  const base = isMacOS ? "fuyu-plugin://localhost" : "http://fuyu-plugin.localhost";
  return `${base}${relativePath.startsWith("/") ? relativePath : `/${relativePath}`}`;
}

export function listenDesktopWidgetsVisibility(
  handler: (payload: DesktopWidgetsVisibility) => void,
): Promise<UnlistenFn> {
  return getCurrentWebviewWindow().listen<DesktopWidgetsVisibility>(DESKTOP_WIDGETS_VISIBILITY_EVENT, ({ payload }) => handler(payload));
}
