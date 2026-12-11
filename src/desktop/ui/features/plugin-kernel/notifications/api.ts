import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

const idsOf = (value: unknown): string[] => (Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : []);

export const NOTIFICATION_PLUGIN_MUTES_CHANGED_EVENT = "notification-plugin-mutes-changed";

export function getPluginNotificationMutes(): Promise<string[]> {
  return invoke<unknown>("get_plugin_notification_mutes").then(idsOf);
}

export function setPluginNotificationsEnabled(pluginId: string, enabled: boolean): Promise<string[]> {
  return invoke<unknown>("set_plugin_notifications_enabled", { pluginId, enabled }).then(idsOf);
}

export function listenPluginNotificationMutesChanged(handler: (ids: string[]) => void): Promise<UnlistenFn> {
  return listen<unknown>(NOTIFICATION_PLUGIN_MUTES_CHANGED_EVENT, ({ payload }) => handler(idsOf(payload)));
}
