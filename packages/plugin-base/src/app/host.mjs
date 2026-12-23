import { PluginActivities } from "./activities.mjs";
import { desktopShell } from "./desktopShell.mjs";
import { PluginExtensions } from "./extensions.mjs";
import { PluginIntents } from "./intents.mjs";
import { IslandControl } from "./island.mjs";
import { IslandSurface } from "./islandSurface.mjs";
import { PluginMacosWidgets } from "./macosWidgets.mjs";
import { PluginMcpTools } from "./mcp-tools.mjs";
import { PluginProcess } from "./process/process.mjs";
import { SettingsOpener } from "./settings.mjs";
import { PluginSound } from "./sound.mjs";
import { PluginTrayCards } from "./tray.mjs";
import { PluginUriRouter } from "./uri.mjs";

export { APP_RENAMED, APP_RENAMED_SPECS, STAGE_ENV_VAR } from "./renamedBuiltins.mjs";
export { ACTIVITY_PRESSED } from "./activities.mjs";
export { EXTENSIONS_BRIDGE_DEF, EXTENSIONS_BRIDGE_NAME, PluginExtensions, REMOTE_CALLBACK_PREFIX } from "./extensions.mjs";
export { connectRemoteForwards } from "./remote-forwards.mjs";
export { installRemoteExtensions, invokeRemoteCallback } from "./remote-extensions.mjs";
export { LEGACY_SEAM_SUNSET_VERSION, installRemoteSeams } from "./remote-seams.mjs";
export { INTENTS_MAX_INLINE_BYTES, INTENTS_MAX_PATHS, INTENTS_SERVICE_NAME, PluginIntents, checkSafePayloadFile, intentsDef, resolveCommandViewHandoff, sanitizeTypedPayload } from "./intents.mjs";
export {
  MACOS_WIDGETS_SERVICE_NAME,
  MACOS_WIDGET_CARD_ID_RE,
  MACOS_WIDGET_SURFACE,
  PluginMacosWidgets,
  macosWidgetsDef,
} from "./macosWidgets.mjs";
export { MCP_TOOL_CALL, MCP_TOOL_CANCEL, MCP_TOOLS_LIST } from "./mcp-tools.mjs";
export { ISLAND_NOTICE_TIMEOUT_MS, ISLAND_REQUEST_EVENT, ISLAND_TIMEOUT_MS, ISLAND_WINDOW } from "./island.mjs";
export {
  ISLAND_SURFACE_ATTENTION_MAX,
  ISLAND_SURFACE_ATTENTION_WINDOW_MS,
  ISLAND_SURFACE_DEBOUNCE_MS,
  ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD,
  ISLAND_SURFACE_RATE_MAX,
  ISLAND_SURFACE_RATE_WINDOW_MS,
  ISLAND_SURFACE_REVEAL_COOLDOWN_MS,
  IslandSurface,
} from "./islandSurface.mjs";
export { TRAY_CARD_DEBOUNCE_MS, TRAY_CARD_SLOT } from "./tray.mjs";
export { SETTINGS_OPEN_METHOD, SETUP_HINT_MAX, setupHint } from "./settings.mjs";
export { PluginSound, SOUND_EVENTS, SOUND_MIN_INTERVAL_MS, SOUND_SERVICE_NAME } from "./sound.mjs";
export { PLUGIN_URI_OPEN, PLUGIN_URI_PREFIX, parsePluginUri } from "./uri.mjs";

export const APP_WINDOW_SHELLS = Object.freeze({ desktop: desktopShell });

export const APP_HOST_EXTENSIONS = Object.freeze([
  Object.freeze({ name: "settingsOpener", create: () => new SettingsOpener() }),
  Object.freeze({ name: "islandControl", create: ({ services }) => new IslandControl({ services }) }),
  Object.freeze({ name: "islandSurface", create: ({ services }) => new IslandSurface({ services }) }),
  Object.freeze({ name: "pluginActivities", create: ({ usage }) => new PluginActivities({ usage }) }),
  Object.freeze({ name: "pluginExtensions", create: ({ services, usage, activation }) => new PluginExtensions({ services, usage, activation }) }),
  Object.freeze({ name: "pluginIntents", create: ({ services }) => new PluginIntents({ services }) }),
  Object.freeze({ name: "pluginMacosWidgets", create: ({ services }) => new PluginMacosWidgets({ services }) }),
  Object.freeze({ name: "pluginSound", create: ({ services }) => new PluginSound({ services }) }),
  Object.freeze({ name: "pluginMcpTools", create: ({ usage }) => new PluginMcpTools({ usage }) }),
  Object.freeze({ name: "pluginTrayCards", create: ({ usage }) => new PluginTrayCards({ usage }) }),
  Object.freeze({ name: "pluginUris", create: ({ activation }) => new PluginUriRouter({ activation }) }),
  Object.freeze({ name: "pluginProcess", create: ({ dir, dataRoot, fetchImpl }) => new PluginProcess({ dir, dataRoot, fetchImpl }) }),
]);
