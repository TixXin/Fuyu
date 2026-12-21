import type { BuiltinPluginName } from "../../i18n/sections/settings/pluginHost";
import type { SettingsCategory } from "./categories";
import type { PluginStatus } from "./usePluginHostStatus";

export const BUILTIN_PAGES: Record<BuiltinPluginName, SettingsCategory> = {
  todos: "todos", calendar: "calendar", music: "music", clipboard: "clipboard", screenshot: "screenshot",
  "file-shelf": "shelf", translation: "translation", "ai-services": "aiServices", "voice-input": "voiceInput", timer: "timer", messages: "messagesIm", "app-notices": "messagesIm",
  agents: "agents", "session-ring": "agentRings", "claude-usage": "agentRings", "cc-connect": "agentPush",
  "ssh-tunnel": "agentRemote", "local-api": "generalApi", "center-pattern": "islandLayout",
  "device-events": "behaviorAlerts", "system-levels": "behaviorAlerts", "caps-lock": "behaviorAlerts", "device-use": "behaviorAlerts",
  search: "shortcuts", ask: "aiServices", "text-actions": "aiServices", actions: "actions", "theme-market": "theme",
  "desktop-widgets": "appearance", "daily-widgets": "islandPanel", "system-widgets": "islandPanel", "peripheral-battery": "behaviorAlerts", sync: "generalSync",
  "plugin-kernel": "pluginsV3", updater: "about",
};

export function milliseconds(ms: number) {
  return ms >= 1000 ? `${(ms / 1000).toFixed(2)} s` : `${ms.toFixed(ms < 10 ? 2 : ms < 100 ? 1 : 0)} ms`;
}

export function megabytes(bytes: number) {
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export function isExternalPlugin(plugin: PluginStatus, builtinIds: ReadonlySet<string>): boolean {
  return !builtinIds.has(plugin.id) && plugin.kind !== "builtin" && plugin.kind !== "essential";
}
