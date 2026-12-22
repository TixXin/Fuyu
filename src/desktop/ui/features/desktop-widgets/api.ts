import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DesktopMonitorInfo,
  DesktopWidgetSize,
  DesktopWidgetsStatus,
} from "./types";

export const DESKTOP_WIDGETS_VISIBILITY_EVENT = "desktop-widgets-visibility";
export const DESKTOP_WIDGETS_FRAME_EVENT = "desktop-widgets-frame";
export const DESKTOP_WIDGETS_MONITORS_EVENT = "desktop-widgets-monitors-changed";
export const DESKTOP_WIDGETS_SETTINGS_CHANGED_EVENT = "desktop-widgets-settings-changed";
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

export function listenDesktopWidgetsMonitors(
  handler: (monitors: DesktopMonitorInfo[]) => void,
): Promise<UnlistenFn> {
  return listen<DesktopMonitorInfo[]>(DESKTOP_WIDGETS_MONITORS_EVENT, ({ payload }) => handler(payload));
}

export type DesktopWidgetsSettingsSnapshot = {
  raw: string | null;
  version: number;
  source?: string | null;
};

export type DesktopWidgetsSaveResult = {
  saved: boolean;
  conflict: boolean;
  raw: string | null;
  version: number;
};

export function loadDesktopWidgetsSettingsFromHost(): Promise<DesktopWidgetsSettingsSnapshot | string | null> {
  return invoke<DesktopWidgetsSettingsSnapshot | string | null>("load_desktop_widgets_settings");
}

export function saveDesktopWidgetsSettingsToHost(
  raw: string,
  options?: { expectedVersion?: number | null; before?: string | null; source?: string | null },
): Promise<DesktopWidgetsSaveResult | string | null> {
  return invoke<DesktopWidgetsSaveResult | string | null>("save_desktop_widgets_settings", {
    raw,
    expectedVersion: options?.expectedVersion ?? null,
    before: options?.before ?? null,
    source: options?.source ?? null,
  });
}

export function listenDesktopWidgetsSettingsChanged(
  handler: (payload: DesktopWidgetsSettingsSnapshot | string) => void,
): Promise<UnlistenFn> {
  return listen<DesktopWidgetsSettingsSnapshot | string>(DESKTOP_WIDGETS_SETTINGS_CHANGED_EVENT, ({ payload }) =>
    handler(payload),
  );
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

export async function askPluginDesktopWidgets(timeoutMs = 500): Promise<PluginDesktopWidgetInfo[]> {
  let stop: UnlistenFn | null = null;
  try {
    return await new Promise<PluginDesktopWidgetInfo[]>((resolve, reject) => {
      setTimeout(() => resolve([]), timeoutMs);
      subscribePluginDesktopWidgets(resolve).then((unlisten) => {
        stop = unlisten;
      }, reject);
    });
  } finally {
    (stop as UnlistenFn | null)?.();
  }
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
