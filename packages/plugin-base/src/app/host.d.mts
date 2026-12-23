import type { HostExtension } from "../host/index.mjs";

export interface PluginSetup {
  hint: string | { "zh-CN"?: string; en?: string } | null;
}

export interface AppPluginStatus {
  setup?: PluginSetup;
}

export interface SettingsOpener {
  attach(rpc: { call(method: string, params: unknown): Promise<unknown> }): void;
  open(plugin: string): Promise<void>;
  setup(plugin: string, state: { needed?: unknown; hint?: unknown } | null | undefined): void;
  setupOf(plugin: string): PluginSetup | null;
  forget(plugin: string): void;
  watch(listener: () => void): () => void;
}

export interface IslandControlHub {
  attach(rpc: { call(method: string, params: unknown): Promise<unknown> }): void;
  attachWindows(windows: { relay?: boolean; connected(): string[]; publish(name: string, data: unknown): void }): () => void;
  request(action: "open" | "openBuiltin" | "collapse", plugin: string, page?: string | null): Promise<unknown>;
  notify(notice: { pluginId: string } & Record<string, unknown>): Promise<boolean>;
  offer(notice: { pluginId: string } & Record<string, unknown>): Promise<{ outcome: "answered" | "away" | "silent"; shown: boolean }>;
  settle(params: { id?: unknown; value?: unknown; error?: { code?: unknown; message?: unknown } | null } | null | undefined, window: string): boolean;
  onNoticeAction(listener: (data: { pluginId: string; action: string }) => void): () => void;
  noticeAction(params: unknown, window: string): boolean;
  timeoutMs: number;
  noticeTimeoutMs: number;
  summonTimeoutMs: number;
}

export interface PluginActivitiesHub {
  attach(rpc: { call(method: string, params: unknown): Promise<unknown>; handle(method: string, handler: (params: unknown) => unknown): void }): void;
  deliver(params: unknown): boolean;
}

export interface PluginTrayCardsHub {
  attach(rpc: { call(method: string, params: unknown): Promise<unknown> }): void;
}

export interface PluginMcpToolInfo {
  plugin: string;
  pluginName: string;
  name: string;
  title: { "zh-CN": string; en: string };
  description: string;
  inputSchema: Record<string, unknown>;
  readOnly: boolean;
}

export interface PluginMcpToolsHub {
  attach(rpc: { handle(method: string, handler: (params: unknown) => unknown): void }): void;
  list(): { tools: PluginMcpToolInfo[] };
  call(params: unknown): Promise<{ text: string }>;
}

export interface PluginUriTarget {
  plugin: string;
  path: string;
  query: Record<string, string>;
  url: string;
}

export type PluginUriOpenStatus = "bad-link" | "not-installed" | "disabled" | "unavailable" | "ok" | "delivered" | "not-listening";

export interface PluginUriOpenResult {
  status: PluginUriOpenStatus;
  plugin?: string;
  displayName?: { "zh-CN"?: string; en?: string } | null;
  path?: string;
  delivered?: number;
}

export interface PluginUriRouterHub {
  listening(plugin: string): boolean;
  open(url: string): Promise<{ plugin?: string; delivered: number }>;
  target(url: unknown): PluginUriOpenResult;
  handle(params: { url: unknown; check?: boolean }): Promise<PluginUriOpenResult>;
}

export interface PluginExtensionsHub {
  list(pointName?: string): unknown[];
}

export interface AppHost {
  settingsOpener: SettingsOpener;
  islandControl: IslandControlHub;
  pluginActivities: PluginActivitiesHub;
  pluginExtensions: PluginExtensionsHub;
  pluginMcpTools: PluginMcpToolsHub;
  pluginTrayCards: PluginTrayCardsHub;
  pluginUris: PluginUriRouterHub;
}

export declare const APP_HOST_EXTENSIONS: readonly HostExtension[];
export declare const APP_WINDOW_SHELLS: Readonly<Record<string, { view(host: any): any; call(call: any): unknown }>>;
export const ACTIVITY_PRESSED: "activityPressed";
export const TRAY_CARD_SLOT: "tray-menu.card/v1";
export const TRAY_CARD_DEBOUNCE_MS: number;
export const MCP_TOOLS_LIST: "mcpToolsList";
export const MCP_TOOL_CALL: "mcpToolCall";
export const MCP_TOOL_CANCEL: "mcpToolCancel";
export const SETTINGS_OPEN_METHOD: "settings.openPlugin";
export const SETUP_HINT_MAX: number;
export const PLUGIN_URI_PREFIX: "fuyu://plugin/";
export const PLUGIN_URI_OPEN: "uriOpen";
export function parsePluginUri(url: unknown): PluginUriTarget | null;
export function setupHint(hint: unknown): PluginSetup["hint"];
export const ISLAND_REQUEST_EVENT: "island.request";
export const ISLAND_WINDOW: "island";
export const ISLAND_TIMEOUT_MS: number;
export const ISLAND_NOTICE_TIMEOUT_MS: number;
export const LEGACY_SEAM_SUNSET_VERSION: "0.5.0";
export function installRemoteSeams(ctx: unknown, link: unknown): { sync(seams: string[] | null | undefined): void; dispose(): void };
