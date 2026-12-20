export type ConnectionState = "connecting" | "open" | "reconnecting" | "failed" | "closed";

export interface HostTarget {
  port: number;
  token: string;
}

export interface SnapshotInfo {
  seq: number;
  fresh: boolean;
}

export interface MinimalSocket {
  send(data: string): void;
  close(code?: number, reason?: string): void;
  addEventListener(type: "open" | "message" | "close", listener: (event: any) => void): void;
}

export interface ConnectOptions<Snapshot = unknown> {
  resolve: () => Promise<HostTarget | null>;
  window: string;
  surface?: string;
  onSnapshot?: (snapshot: Snapshot, info: SnapshotInfo) => void;
  onEvent?: (name: string, data: unknown) => void;
  onState?: (state: ConnectionState, detail?: string) => void;
  open?: (url: string) => MinimalSocket;
  retryMs?: number[];
  callTimeoutMs?: number;
}

export interface HostConnection {
  readonly state: ConnectionState;
  call<T = unknown>(method: string, params?: unknown, options?: { timeoutMs?: number }): Promise<T>;
  ready(timeoutMs?: number): Promise<boolean>;
  close(): void;
}

export declare class HostCallError extends Error {
  constructor(code: string, message: string, data?: unknown);
  code: string;
  data?: unknown;
}

export function connectHost<Snapshot = unknown>(options: ConnectOptions<Snapshot>): HostConnection;

export {
  BUILTIN,
  createSlots,
  sanitizeSlotProps,
  SlotError,
  slotWindow,
  type DefinedSlotHandle,
  type DefinedSlotRenderOptions,
  type PublicSlotContribution,
  type SlotAcceptMode,
  type SlotAddOptions,
  type SlotBoundaryFailure,
  type SlotErrorCode,
  type SlotItem,
  type SlotItemInput,
  type SlotRegistry,
  type SlotRule,
} from "./slots.mjs";
import type { DefinedSlotHandle, SlotItemInput, SlotRegistry, SlotRule } from "./slots.mjs";

export declare class Slots {
  add(name: string, item: SlotItemInput): () => Promise<void>;
  define(name: string, spec?: SlotRule): DefinedSlotHandle;
}

export interface DesktopWidgetManifestMeta {
  defaultSize?: "s" | "m" | "l" | "w" | "xl";
  resizable?: boolean;
  supportsFrameless?: boolean;
  lockChrome?: boolean;
}

export interface ClientEntry {
  id: string;
  plugin: string;
  window: string;
  path: string;
  version: string;
  stylePath?: string;
  styleVersion?: string;
  token?: string;
  slots?: readonly string[];
  slotPoints?: Readonly<Record<string, SlotRule>>;
  official?: boolean;
  desktopWidgets?: DesktopWidgetManifestMeta;
  experimental?: readonly string[];
  permissions?: readonly string[];
}

export interface DormantSlotEntry {
  plugin: string;
  displayName: Record<string, string> | null;
  icon: string | null;
  windows: readonly string[];
  slots: readonly string[];
  desktopWidgets?: DesktopWidgetManifestMeta;
}

export interface ClientWakeResult {
  plugin: string;
  window: string;
  active: boolean;
}

export interface ClientStatus {
  plugin: string;
  state: "loading" | "running" | "failed";
  error?: string;
}

export interface ClientLoader {
  sync(entries: ClientEntry[]): Promise<void>;
  status(): Map<string, ClientStatus>;
  stop(): Promise<unknown>;
}

export interface PluginMessage {
  plugin: string;
  topic: string;
  data: unknown;
}

export interface Bridge {
  call(plugin: string, method: string, params?: unknown): Promise<unknown>;
  subscribe(listener: (message: PluginMessage) => void): () => void;
  deliver(message: PluginMessage): void;
}

export function createBridge(call: (method: string, params?: unknown) => Promise<unknown>): Bridge;

export type * from "../app/client.mjs";
import type { AppClientService, AppLoaderOptions } from "../app/client.mjs";

export interface ScopedPluginConnection {
  bridge?: Bridge;
  services?: import("./services.mjs").ServiceProxy;
  ready?: PromiseLike<unknown>;
  close?: () => void;
}

export type { LocaleId, LocalizedText } from "../protocol.mjs";
export type { WindowContext, WindowIslandApi, WindowServicesApi } from "../index.mjs";
import type { LocaleId, LocalizedText } from "../protocol.mjs";

export interface LocaleStore {
  current(): LocaleId;
  set(next: unknown): boolean;
  onChange(listener: (locale: LocaleId) => void): () => void;
  pick(map: LocalizedText | null | undefined): string;
}

export interface DocumentLocaleObserver {
  observe(target: unknown, options: { attributes: boolean; attributeFilter: string[] }): void;
  disconnect(): void;
}

export type DocumentLocaleObserverConstructor = new (callback: () => void) => DocumentLocaleObserver;

export interface DocumentLocaleOptions {
  document?: { documentElement?: { lang?: string } | null } | null;
  window?: {
    localStorage?: { getItem(key: string): string | null } | null;
    addEventListener?(type: "storage", listener: (event: { key: string | null }) => void): void;
    removeEventListener?(type: "storage", listener: (event: { key: string | null }) => void): void;
  } | null;
  storageKey?: string;
  MutationObserver?: DocumentLocaleObserverConstructor | null;
}

export interface PluginLocaleClient {
  current(): LocaleId;
  pick(map: LocalizedText | null | undefined): string;
  onChange(listener: (locale: LocaleId) => void): () => void;
  bind(ctx: { locale?: PluginLocaleLike | null } | PluginLocaleLike | null | undefined): () => void;
}

export interface PluginLocaleLike {
  readonly current: LocaleId | (() => LocaleId);
  onChange(listener: (locale: LocaleId) => void): (() => void) | (() => Promise<void>);
}

export declare const DEFAULT_LOCALE: "zh-CN";
export function normalizeLocale(value: unknown): LocaleId;
export function pickLocale(map: LocalizedText | null | undefined, locale?: string): string;
export function createLocaleStore(initial?: string): LocaleStore;
export function bindDocumentLocale(store: LocaleStore, options?: DocumentLocaleOptions): () => void;
export function createPluginLocaleClient(initialCtx?: { locale?: PluginLocaleLike | null } | PluginLocaleLike | null, fallback?: string): PluginLocaleClient;
export { PLUGIN_THEME_TOKENS, pluginTokensCss, pluginViewPillCss, SLOT_THEME, SLOT_THEME_SET, type PluginThemeTokenName, type PluginThemeTokenSpec } from "../tokens.mjs";

export declare class PluginLocale {
  readonly current: LocaleId;
  onChange(listener: (locale: LocaleId) => void): () => Promise<void>;
  pick(map: LocalizedText | null | undefined): string;
}

export interface WindowDevLogRecord {
  level: "error" | "warn" | "info" | "debug";
  source: "console" | "error" | "rejection" | "load";
  text: string;
}

export declare const DEV_LOG_METHOD: "devlog.write";

export function createLoader(options: {
  registry: SlotRegistry;
  bridge?: Bridge;
  connectPlugin?: ((entry: ClientEntry) => ScopedPluginConnection | null) | null;
  base: string;
  appServices?: readonly AppClientService[];
  locale?: LocaleStore | null;
  importModule?: (url: string) => Promise<any>;
  checkFile?: (url: string) => Promise<void>;
  loadStyle?: (url: string) => Promise<string>;
  onStatus?: (status: Map<string, ClientStatus>) => void;
  sendDevLog?: ((plugin: string, records: WindowDevLogRecord[]) => Promise<unknown>) | null;
} & AppLoaderOptions & Record<string, unknown>): ClientLoader;
export { createServiceProxy, type ServiceCall, type ServiceEventMessage, type ServiceProxy } from "./services.mjs";
export { createWindowServices, type WindowProvideOptions, type WindowServices } from "./window-services.mjs";
