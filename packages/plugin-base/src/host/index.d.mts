import type { Context } from "cordis";
import type { ManifestIssue, ValidateManifestOptions } from "@fuyu/plugin-manifest";
import type { LocaleId, LocalizedText, ServiceCallName } from "../protocol.mjs";
import type { ServiceEntry } from "../services.mjs";
import type { AppHost, AppPluginStatus } from "../app/host.mjs";
import type { DiagnosisProblem, PluginDiagnosis } from "../diagnosis.mjs";
import type { SlotRule } from "../slot-props.mjs";

export * from "../app/host.mjs";
export type { HostContext, HostIslandApi } from "../index.mjs";
export type { DiagnosisCode, DiagnosisLevel, DiagnosisProblem, DiagnosisUse, DiagnosisUser, PluginDiagnosis } from "../diagnosis.mjs";

export interface LogEntry {
  at: number;
  type: "error" | "warn" | "info" | "debug";
  name: string;
  text: string;
}

export type PluginState = "disabled" | "loading" | "waiting" | "running" | "failed" | "stopped" | "unloading" | "auto-disabled" | "safe-mode" | "bisect";

export type PluginKind = "essential" | "builtin" | "third-party";

export type PluginLayer = "essential" | "foundation" | "official" | "third-party";

export type WorkerDomain = "official" | "third-party";

export type SafeMode = "third-party" | "foundation" | "minimal";

export interface PluginUsage {
  cpuMs: number;
  calls: number;
  applyMs: number | null;
  starts: number;
  timers: number;
  listeners: number;
  services: number;
  clients: number;
  errors: number;
  heapBytes?: number | null;
  heapDeltaBytes?: number | null;
}

export interface PluginRequirementMissing {
  id: string;
  range: string;
  found: string | null;
  off: boolean;
}

export interface PluginEnhancementStatus {
  id: string;
  range: string;
  found: string | null;
  off: boolean;
  active: boolean;
}

export interface PluginStatus extends AppPluginStatus {
  id: string;
  name: string;
  state: PluginState;
  kind?: PluginKind;
  waitingFor?: string[];
  error?: string;
  reason?: string;
  blocked?:
    | { by: "errors"; errors: number; windowMs: number }
    | { by: "hang" | "oom" | "crash"; hangMs?: number; quotaMb?: number }
    | { by: "safe-mode"; mode: SafeMode }
    | { by: "manifest"; errors: ManifestIssue[] }
    | { by: "requires"; missing: PluginRequirementMissing[] }
    | { by: "bisect" };
  lastError?: { at: number; text: string };
  devLog?: { unseenErrors: number; lastErrorAt: number | null };
  usage?: PluginUsage;
  source?: PluginSource;
  displayName?: Record<string, string>;
  undeclared?: { provides?: string[]; client?: string[]; slots?: string[]; commands?: string[]; network?: string[] };
  disabledServices?: string[];
  provides?: string[];
  permissions?: string[];
  requires?: Record<string, string>;
  enhances?: PluginEnhancementStatus[];
  replacedServices?: Array<{ service: string; by: string }>;
}

export type PluginSource = "builtin" | "market" | "manual" | "dev" | "file";

export interface PluginConfigError {
  kind: "corrupt" | "partial";
  file: string;
  message: string;
  backup: string | null;
  skipped: number;
}

export interface HostInfo {
  pid: number;
  node: string;
  startedAt: number;
  safe: SafeMode | null;
  dev: boolean;
  configError?: PluginConfigError | null;
  rssBytes: number;
  heapUsedBytes: number;
  externalBytes?: number;
  arrayBuffersBytes?: number;
  cpuMs: number;
}

export interface BisectAnswer {
  off: string[];
  unknown: string[];
}

export interface FaultLimit {
  errors: number;
  windowMs: number;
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
  slots?: string[];
  desktopWidgets?: DesktopWidgetManifestMeta;
  experimental?: string[];
  permissions?: string[];
}

export interface DormantSlotEntry {
  plugin: string;
  displayName: Record<string, string> | null;
  icon: string | null;
  windows: string[];
  slots: string[];
  desktopWidgets?: DesktopWidgetManifestMeta;
}

export interface ClientWakeResult {
  plugin: string;
  window: string;
  active: boolean;
}

export type { ServiceEntry, ServicesApi } from "../services.mjs";

export interface ServiceError extends Error {
  code: string;
  data?: unknown;
}

export interface ServiceWindows {
  connected(): string[];
  publish(name: string, data: unknown, options?: { plugin?: string; peer?: boolean }): void;
}

export interface ServiceHub {
  list(): ServiceEntry[];
  watch(onChange: (services: ServiceEntry[]) => void): () => void;
  attachWindows(windows: ServiceWindows): () => void;
  windowCall(method: ServiceCallName, params: unknown, window: string, plugin?: string, progress?: (data: unknown) => void, limited?: boolean): unknown;
  dropSubscriber(subscriber: string): void;
}

export function serviceError(code: string, message: string, data?: unknown): ServiceError;

export interface RustCallOptions {
  timeoutMs?: number;
  onProgress?: (data: any) => void;
}

export interface RustApi {
  call<Result = unknown>(method: string, params?: unknown, options?: RustCallOptions): Promise<Result>;
  on(event: string, listener: (data: any) => void): () => Promise<void>;
}

export interface HostRpc {
  handle(method: string, handler: (params: any) => unknown): void;
  call(method: string, params: unknown, options?: { timeoutMs?: number; onProgress?: (data: any) => void; signal?: unknown }): Promise<any>;
}

export const RUST_TIMEOUT_MS: number;
export const LEGACY_BUILTIN_RUST_CALLERS: readonly string[];
export function isRustCallerAllowed(entry: { options?: Record<string, unknown> } | null | undefined, allowBuiltins?: Iterable<string>): boolean;
export function rustError(code: string, message: string, data?: unknown): ServiceError;
export class RustBridge {
  constructor(usage?: unknown, options?: { allowBuiltins?: Iterable<string> });
  install(ctx: Context): () => void;
  attach(rpc: HostRpc): void;
  counts(): Record<string, number>;
}

export interface HostExtensionInstance {
  install?(ctx: Context): unknown;
  attach?(rpc: HostRpc): unknown;
  attachWindows?(windows: { connected(): string[]; publish(name: string, data: unknown): void }): unknown;
  windowCall?(method: string, params: any, window: string, plugin: string | null): { value: unknown } | undefined;
  statusOf?(plugin: string, state: PluginState): Record<string, unknown> | null;
  watch?(listener: () => void): () => void;
}

export interface HostExtension {
  name: string;
  create(context: { dir: string; dataRoot: string; services: ServiceHub; usage: unknown; activation: unknown }): HostExtensionInstance;
}

export interface HostClock {
  setTimeout(callback: (...args: any[]) => void, ms?: number, ...args: any[]): unknown;
  clearTimeout(handle: any): void;
  setInterval(callback: (...args: any[]) => void, ms?: number, ...args: any[]): unknown;
  clearInterval(handle: any): void;
}

export interface HostOptions {
  dir: string;
  config?: string;
  builtins?: string | null;
  dataDir?: string | null;
  appVersion?: string | null;
  locale?: string;
  apiNames?: string[];
  extensions?: readonly HostExtension[];
  watch?: boolean;
  dev?: boolean;
  safe?: SafeMode | null;
  bisect?: string[];
  faultLimit?: Partial<FaultLimit>;
  onLog?: (entry: LogEntry) => void;
  rpc?: HostRpc | null;
  fetchImpl?: (input: any, init?: any) => Promise<any>;
  useRealTransport?: boolean;
  interceptNet?: boolean;
  strictNet?: boolean;
  clock?: HostClock;
  now?: () => number;
  accessSaveMs?: number;
  tier?: "all" | "main" | "restricted" | "worker" | "process";
  onlyPlugin?: string | Set<string> | string[] | null;
  memorySampling?: boolean;
  idleCheckMs?: number;
  upgradeTimeoutMs?: number;
  suspendTimeoutMs?: number;
  maxSnapshotBytes?: number;
  enableWorkerPool?: boolean;
  workerPoolOptions?: Record<string, unknown>;
  initialSnapshots?: Record<string, unknown> | null;
  rustAllowlist?: Iterable<string>;
  mainHostOfficialAllowlist?: Iterable<string>;
  remote?: { remoteService(name: string, method: string, params: unknown, caller: { plugin?: string | null }): Promise<unknown>; listen(name: string, event: string, plugin?: string | null): (() => void) | void } | null;
}

export type AccessKind = "services" | "network" | "files" | "programs";

export interface AccessEntry {
  name: string;
  first: number;
  last: number;
  count: number;
  detail: string[];
  fresh: boolean;
  ip?: boolean;
  undeclared?: boolean;
  folded?: boolean;
}

export interface PluginAccess {
  plugin: string;
  version: string | null;
  since: number | null;
  previousVersion: string | null;
  recording: Record<AccessKind, boolean>;
  kinds: Record<AccessKind, AccessEntry[]>;
  dropped: Partial<Record<AccessKind, number>>;
}

export declare class HostLocale {
  constructor(initial?: string);
  install(ctx: Context): () => void;
  current(): LocaleId;
  set(next: unknown): boolean;
  watch(listener: (locale: LocaleId) => void): () => void;
}

export interface Host extends AppHost {
  ctx: Context;
  logs: LogEntry[];
  status(): PluginStatus[];
  diagnose(): PluginDiagnosis[];
  diagnose(plugin: string): PluginDiagnosis | null;
  watchStatus(onChange: (status: PluginStatus[]) => void, tickMs?: number, tickWhen?: (() => boolean) | null): () => void;
  info(): HostInfo;
  sampleMemory(): Promise<Map<string, number> | null>;
  builtins(): { id: string; kind: Exclude<PluginKind, "third-party"> }[];
  fault(plugin: string, error: unknown): boolean;
  reloadDev(plugin: string): number;
  bisect(off: string[]): BisectAnswer;
  clients(window?: string): ClientEntry[];
  dormantSlots(window?: string): DormantSlotEntry[];
  slotPoints(): Record<string, SlotRule & { owner: string; active: boolean }>;
  wakeClient(plugin: string, window?: string): Promise<ClientWakeResult>;
  timers(): Record<string, number>;
  rustListeners(): Record<string, number>;
  watchClients(onChange: (clients: ClientEntry[]) => void): () => void;
  serviceHub: ServiceHub;
  extensions: HostExtensionInstance[];
  locale: HostLocale;
  services(): ServiceEntry[];
  watchServices(onChange: (services: ServiceEntry[]) => void): () => void;
  access(plugin: string): PluginAccess | Promise<PluginAccess>;
  tier: "all" | "main" | "restricted" | "worker" | "process";
  restrictedIds(): string[];
  isolatedIds(): string[];
  workerPool?: unknown;
  isolated?: unknown;
  saveAccess(): void;
  settle(): Promise<unknown>;
  stop(): Promise<void>;
}

export function startHost(options: HostOptions): Promise<Host>;
export const FIBER_UNLOADING_STATE: "unloading";
export function isPluginUnloading(ctx: Context): boolean;
export function pluginStatus(ctx: Context, logs?: LogEntry[]): PluginStatus[];
export function diagnose(ctx: Context, statuses: PluginStatus[], options?: { appVersion?: string | null; ignoredConfig?: ((plugin: string) => string[]) | null }): PluginDiagnosis[];
export function classifyFailure(error: unknown, text: string, ctx?: Context | null): DiagnosisProblem;
export declare const HOST_PROVIDER: "host";
export const FAULT_LIMIT: FaultLimit;
export const KINDS: readonly PluginKind[];
export const LAYERS: readonly PluginLayer[];
export const WORKER_DOMAINS: readonly WorkerDomain[];
export const MAIN_HOST_OFFICIAL_PACKAGES: readonly string[];
export const RESTRICTED_BLOCKED_SERVICES: readonly string[];
export const SAFE_MODES: Record<SafeMode, readonly PluginLayer[]>;
export function kindOf(options: { kind?: unknown } | undefined): PluginKind;
export function layerOf(options: Record<string, unknown> | undefined): PluginLayer;
export function workerDomainOf(options: Record<string, unknown> | undefined): WorkerDomain;
export function isFoundationPackageId(id: unknown): boolean;
export function isVerifiedOfficialOption(options: Record<string, unknown> | undefined): boolean;
export function isMainHostOfficialAllowed(options: Record<string, unknown> | undefined, allowlist?: Iterable<string>): boolean;
export function shareModules(entries: Record<string, string>): void;

export interface WindowTokenBinding {
  window: string;
  windowId: string;
  owner: string;
  plugin?: string | null;
  shell?: boolean;
}

export interface WindowSocket {
  port: number;
  token: string;
  peerConnected(): boolean;
  issueWindowToken(binding: WindowTokenBinding): string;
  refreshShells(): void;
  publish(name: string, data: unknown): void;
  windows(): string[];
  subscribers(): string[];
  close(): Promise<void>;
}

export interface WindowSocketOptions {
  origins: readonly string[];
  snapshot: () => unknown;
  onCall: (method: string, params: unknown, window: string) => unknown;
  onPeerClose?: (() => void) | null;
  onSubscriberClose?: ((subscriber: string) => void) | null;
  helloWithinMs?: number;
  windowTokenIdleMs?: number;
  host?: string;
}

export function openWindowSocket(options: WindowSocketOptions): Promise<WindowSocket>;
export function watchStatus(ctx: Context, logs: LogEntry[], onChange: (status: PluginStatus[]) => void, options?: { delayMs?: number; tickMs?: number; tickWhen?: (() => boolean) | null }): () => void;

export interface PluginWindowFile {
  window: string;
  file: string;
}

export interface DeclaredUse {
  provides: string[];
  client: string[];
  slots: string[];
  commands: string[];
  network: string[];
  permissions?: string[];
  experimental: string[];
}

export interface BuiltinPlugin {
  id: string;
  kind: Exclude<PluginKind, "third-party">;
  layer?: "foundation" | "official";
  root: string;
  host: string | null;
  clients: PluginWindowFile[];
  declared: DeclaredUse | null;
  displayName?: Record<string, string> | null;
  commands?: Array<{ id: string; title: Record<string, string>; keybinding?: string }>;
  configSchema?: Record<string, unknown> | null;
  activation?: unknown[] | null;
  idleUnload?: number | null;
}

export interface PluginPackage {
  package: string;
  version: string;
  displayName: Record<string, string> | null;
  icon: string | null;
  host: string | null;
  clients: PluginWindowFile[];
  commands: Array<{ id: string; title: Record<string, string>; keybinding?: string }>;
  network: string[];
  permissions?: string[];
  experimental: string[];
  configSchema: Record<string, unknown> | null;
  activation?: unknown[] | null;
  idleUnload?: number | null;
  declared: DeclaredUse;
}

export interface BuiltinCatalog {
  dir: string;
  plugins: BuiltinPlugin[];
}

export const BUILTINS_FILE: "builtins.json";
export const BUILTINS_FORMAT: 1;
export const BUILTIN_PREFIX: "builtin";
export const NON_REPLACEABLE_SERVICES: readonly string[];
export function readBuiltins(dir: string): BuiltinCatalog;
export const MIGRATION_STATE_FILE: "builtin-migration.json";
export const MIGRATION_WATCHDOG_MS: 60000;
export const RENAMED: Readonly<Record<string, string>>;
export const RENAMED_SPECS: Readonly<Record<string, {
  readonly oldId: string;
  readonly target: string;
  readonly stage: 1 | 2 | 3;
  readonly requiredServices: readonly string[];
  readonly shortcutSettings?: Readonly<Record<string, string>>;
}>>;
export function readMigrationState(dir: string): { version: number; entries: Record<string, Record<string, unknown>>; corrupt?: string };
export function prepareBuiltinMigration(options: { dir: string; config?: string; dataDir?: string | null; specs?: Record<string, unknown>; legacyShortcuts?: Record<string, Record<string, string>> | null; now?: () => number }): { version: number; entries: Record<string, Record<string, unknown>>; corrupt?: string };
export function runStage1Validation(options: { dir: string; config?: string; dataDir?: string | null; specs?: Record<string, unknown>; layoutRaw?: string | null; now?: () => number }): Record<string, Record<string, unknown>>;
export const DATA_DIR: "data";
export function dataDirOf(root: string, id: string): string;
export const PACKAGES_DIR: "packages";
export const DEV_PREFIX: "dev";
export const INSTALLED_SOURCES: readonly ["market", "manual"];
export const SOURCES: readonly ["market", "manual", "dev"];
export function readManifest(root: string, options: ValidateManifestOptions): PluginPackage;
export const KEYBINDINGS_FILE: "keybindings.json";
export const CONFIG_FILE: "config.json";
export const PLUGIN_META_FILE: "plugin-versions.json";
export const UPGRADE_TIMEOUT_MS: number;
export const SUSPEND_TIMEOUT_MS: number;
export const MAX_SNAPSHOT_BYTES: number;
export const WINDOW_RULES_FILE: "window-rules.json";
export const MAX_WINDOWS_PER_PLUGIN: 8;
export const MAX_WINDOWS_TOTAL: 24;
export const DEFAULT_LOCALE: "zh-CN";
export function normalizeLocale(value: unknown): LocaleId;
export function pickLocale(map: LocalizedText | null | undefined, locale?: string): string;
