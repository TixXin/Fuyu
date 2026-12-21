import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export const PLUGIN_DESKTOP_WIDGET_GRANTS_CHANGED_EVENT = "desktop-widgets-plugin-grants-changed";

export interface PluginDesktopWidgetGrant {
  pluginId: string;
  updatedAt: number;
}

export function getPluginDesktopWidgetGrants(): Promise<PluginDesktopWidgetGrant[]> {
  return invoke<PluginDesktopWidgetGrant[]>("get_plugin_desktop_widget_grants");
}

export function setPluginDesktopWidgetGrant(
  pluginId: string,
  granted: boolean,
): Promise<PluginDesktopWidgetGrant | null> {
  return invoke<PluginDesktopWidgetGrant | null>("set_plugin_desktop_widget_grant", { pluginId, granted });
}

export function revokePluginDesktopWidgetGrants(pluginId: string): Promise<boolean> {
  return invoke<boolean>("revoke_plugin_desktop_widget_grants", { pluginId });
}

export function listenPluginDesktopWidgetGrantsChanged(
  handler: (grants: PluginDesktopWidgetGrant[]) => void,
): Promise<UnlistenFn> {
  return listen<PluginDesktopWidgetGrant[]>(PLUGIN_DESKTOP_WIDGET_GRANTS_CHANGED_EVENT, (event) =>
    handler(event.payload),
  );
}

export function saveDesktopWidgetsCanvasSettings(
  raw: string,
  before: string | null,
): Promise<unknown> {
  return invoke("save_desktop_widgets_settings", {
    raw,
    expectedVersion: null,
    before,
    source: "settings",
  });
}

export function setDesktopWidgetsCanvasEnabled(
  enabled: boolean,
  monitorKey: string | null,
  monitorKeys: string[],
): Promise<unknown> {
  return invoke("set_desktop_widgets_enabled", { enabled, monitorKey, monitorKeys });
}
