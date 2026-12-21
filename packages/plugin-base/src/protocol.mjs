export { SERVICE_NAME } from "@fuyu/plugin-manifest/names";
export { DEFAULT_LOCALE, normalizeLocale, pickLocale } from "./locale.mjs";
export { isReservedCombo, KeyBindingError, parseKeyCombo, RESERVED_KEYS } from "./keys.mjs";
export { PLUGIN_THEME_TOKENS, pluginTokensCss, pluginViewPillCss, SLOT_THEME, SLOT_THEME_SET } from "./tokens.mjs";
import { APP_HOST_EXPORTS, APP_INTERFACES } from "./app/interfaces.mjs";
import { APP_CTX_MEMBERS } from "./app/protocol.mjs";

export const HOST_PROTOCOL = 2;
export const WINDOW_PROTOCOL = 1;

export const CLOSE = {
  stopping: 4000,
  badToken: 4401,
  badOrigin: 4403,
  noHello: 4408,
  badProtocol: 4426,
};

export const SERVICE_CALLS = ["service.call", "service.on", "service.off"];


export const SERVICE_TIMEOUT_MS = 30_000;

export const WINDOW_ORIGINS = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];
export const PEER_ORIGIN = "fuyu-plugin-host://restricted";
export const INTERFACES = APP_INTERFACES;
export const HOST_EXPORTS = APP_HOST_EXPORTS;
const experimentalOf = (kind) => Object.entries(INTERFACES).filter(([, item]) => item.kind === kind && item.experimental === true);
export const EXPERIMENTAL_SERVICES = Object.freeze(experimentalOf("service").map(([name]) => name));
export const CTX_MEMBERS = Object.freeze(["clients", "commands", "config", "http", "locale", "storage", "windows", ...APP_CTX_MEMBERS].sort());
export const EXTENSION_POINTS = Object.freeze(Object.entries(INTERFACES).filter(([, item]) => item.kind === "seam").map(([name]) => name));
export const INJECTABLE = Object.freeze([...CTX_MEMBERS, ...EXTENSION_POINTS]);
export const PEER_WINDOW = "peer";

export const SHARED_MODULES = {
  react: "__shared/react.js",
  "react/jsx-runtime": "__shared/react-jsx-runtime.js",
  "fuyu-plugin/ui": "__shared/ui.js",
};

export const EXPERIMENTAL_MODULES = Object.freeze(Object.fromEntries(experimentalOf("module").map(([name, item]) => [item.module, name])));

export const HOST_SHARED_MODULES = ["@fuyu/plugin-base", "fuyu-plugin", "@fuyu/plugin-base/services"];

export const HOST_SLOTS = Object.freeze(["tray-menu.card/v1"]);

export const SLOTS = {
  "island.page/v1": { kind: "list", perPlugin: 2, meta: ["title", "icon", "shortcutOrder", "headerDot", "enabled", "fallback", "fold"] },
  "island.header/v1": { kind: "list", perPlugin: 1, meta: ["enabled"] },
  "island.collapsed/v1": { kind: "list", perPlugin: 2, meta: ["group", "width", "hideable", "shown", "opens", "label"] },
  "island.collapsed-center/v1": { kind: "single", perPlugin: 1, meta: ["width", "shown"] },
  "island.widget/v1": { kind: "list", perPlugin: 8, meta: ["sizes", "label", "group", "icon"] },
  "desktop.widget/v1": {
    kind: "list",
    perPlugin: 8,
    meta: ["label", "description", "icon", "sizes", "defaultSize", "resizable", "defaultChrome", "lockChrome", "allowCustomBackdrop", "multipleInstances", "configSchema"],
  },
  "island.alert/v1": { kind: "list", perPlugin: 1, builtinOnly: true, deprecated: { since: "0.3.19-beta.4", use: "island.surface/v1", note: "transitional built-in path; use flashWings on island.surface/v1" }, meta: ["trailing", "popup"] },
  "island.notice/v1": { kind: "list", perPlugin: 1, builtinOnly: true, deprecated: { since: "0.3.19-beta.4", use: "island.surface/v1", note: "transitional built-in path; use showBanner on island.surface/v1" }, meta: ["active", "actions"] },
  "island.line/v1": { kind: "list", perPlugin: 2, builtinOnly: true, deprecated: { since: "0.3.19-beta.4", use: "island.surface/v1", note: "transitional built-in path; use setLine on island.surface/v1" }, meta: [] },
  "island.side/v1": { kind: "list", perPlugin: 2, builtinOnly: true, deprecated: { since: "0.3.19-beta.4", use: "island.surface/v1", note: "transitional built-in path; use setSideRow on island.surface/v1" }, meta: [] },
  "island.overlay/v1": { kind: "list", perPlugin: 1, meta: [] },
  "island.runner/v1": { kind: "list", perPlugin: 1, meta: [] },
  "island.dev/v1": { kind: "list", max: 3, perPlugin: 1, meta: [] },
  "side-dock.action/v1": { kind: "list", max: 6, perPlugin: 2, meta: ["label", "run"] },
  "settings.category/v1": { kind: "list", perPlugin: 2, meta: ["group", "icon", "tabs", "available", "feature", "aliases"] },
  "settings.section/v1": { kind: "list", perPlugin: 4, groupBy: "category", meta: ["category"] },
  "settings.runner/v1": { kind: "list", perPlugin: 1, meta: [] },
  "settings.layout/v1": { kind: "list", perPlugin: 2, experimental: true, protectedIds: ["classic"], meta: ["title", "description", "defaultSize", "initialCategory"] },
  "plugin-window.view/v1": { kind: "list", perPlugin: 8, meta: ["windowId", "title"] },
};
