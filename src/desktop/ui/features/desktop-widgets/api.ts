import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DesktopCursorTarget } from "./dragCoords";
import type { CanvasFrame } from "./frame";
import { isMacOS } from "../../lib/platform";
import type {
  DesktopMediaGrantInfo,
  DesktopMonitorInfo,
  DesktopWidgetRect,
  DesktopWidgetSize,
  DesktopWidgetsStatus,
  DesktopWidgetsVisibility,
} from "./types";

export const DESKTOP_WIDGETS_VISIBILITY_EVENT = "desktop-widgets-visibility";
export const DESKTOP_WIDGETS_FRAME_EVENT = "desktop-widgets-frame";
export const DESKTOP_WIDGETS_MONITORS_EVENT = "desktop-widgets-monitors-changed";
const BAR_USAGE_REQUEST_EVENT = "plugin-bar-usage-request";
const BAR_USAGE_REPORT_EVENT = "plugin-bar-usage-report";

export type PluginDesktopWidgetInfo = {
  id: string;
  owner: string;
  name: string;
  plugin: string;
  sizes: DesktopWidgetSize[];
};

export function setDesktopWidgetsEnabled(
  enabled: boolean,
  monitorKey: string | null,
  monitorKeys?: readonly string[],
): Promise<DesktopWidgetsStatus> {
  return invoke<DesktopWidgetsStatus>(
    "set_desktop_widgets_enabled",
    monitorKeys ? { enabled, monitorKey, monitorKeys } : { enabled, monitorKey },
  );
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
  return listen<DesktopWidgetsVisibility>(DESKTOP_WIDGETS_VISIBILITY_EVENT, ({ payload }) => handler(payload));
}

export function listenDesktopWidgetsMonitors(
  handler: (monitors: DesktopMonitorInfo[]) => void,
): Promise<UnlistenFn> {
  return listen<DesktopMonitorInfo[]>(DESKTOP_WIDGETS_MONITORS_EVENT, ({ payload }) => handler(payload));
}

function parsePluginWidgets(payload: unknown): PluginDesktopWidgetInfo[] {
  if (!payload || typeof payload !== "object") return [];
  const data = payload as { widgets?: unknown; desktopWidgets?: unknown };
  const combined = [
    ...(Array.isArray(data.desktopWidgets) ? data.desktopWidgets : []),
    ...(Array.isArray(data.widgets) ? data.widgets : []),
  ];
  const seen = new Set<string>();
  const out: PluginDesktopWidgetInfo[] = [];
  for (const item of combined) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    const id = typeof record.id === "string" ? record.id.trim() : "";
    const owner = typeof record.owner === "string" ? record.owner.trim() : "";
    const name = typeof record.name === "string" ? record.name.trim() : "";
    const plugin = typeof record.plugin === "string" ? record.plugin.trim() : owner;
    const sizes = Array.isArray(record.sizes)
      ? record.sizes.filter((size): size is DesktopWidgetSize => size === "s" || size === "m" || size === "l" || size === "w" || size === "xl")
      : [];
    if (!id || !owner || !name || sizes.length === 0 || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, owner, name, plugin, sizes });
  }
  return out;
}

export async function subscribePluginDesktopWidgets(
  handler: (widgets: PluginDesktopWidgetInfo[]) => void,
): Promise<UnlistenFn> {
  const requestId = Date.now();
  const unlisten = await listen<unknown>(BAR_USAGE_REPORT_EVENT, ({ payload }) => {
    handler(parsePluginWidgets(payload));
  });
  await emit(BAR_USAGE_REQUEST_EVENT, { id: requestId }).catch(() => undefined);
  return unlisten;
}
