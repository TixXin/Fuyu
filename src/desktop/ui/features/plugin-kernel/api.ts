import { invoke } from "@tauri-apps/api/core";
import { emit, emitTo, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { listenIslandEntry, openIslandEntry } from "../../lib/island-entry/api.ts";
import { ISLAND_MIRROR_FRAME, ISLAND_MIRROR_REQUEST, readMirrorFrame, type MirrorFrame } from "./barMirror.ts";
import { PLUGIN_BAR_USAGE_REPORT, PLUGIN_BAR_USAGE_REQUEST, readBarUsageReport, type BarUsageReport } from "./barUsage.ts";
import { ISLAND_PLUGIN_PAGE_EVENT, islandPluginPageRequest, readIslandPluginPageRequest, type IslandPluginPageRequest } from "./islandPageRequest.ts";
import { ISLAND_PLUGIN_SPOTLIGHT_EVENT, readIslandSpotlightRequest, type IslandSpotlightRequest } from "./islandSpotlight.ts";
import {
  normalizeV2MigrationSnapshot,
  type V2MigrationDismissTarget,
  type V2MigrationSnapshot,
} from "./v2Migration.ts";
import type {
  ActivePointerWatcher,
  BuiltinConfigValue,
  BuiltinDiagnosticsReport,
  BuiltinPlugin,
  HostConnection,
  HostMemory,
  HostNodeArchiveGuide,
  PendingPluginPackage,
  PluginPointerGrant,
  PluginSystemGrant,
  PointerAuditEntry,
  PointerScope,
  SystemControlAuditEntry,
  SystemControlScope,
} from "./types.ts";

export type { V2MigrationDismissTarget, V2MigrationSnapshot } from "./v2Migration.ts";
export type {
  ActivePointerWatcher,
  BackgroundStatus,
  BuiltinConfigValue,
  BuiltinDiagnosticsReport,
  BuiltinPlugin,
  BuiltinPluginKind,
  BuiltinWindowUsage,
  HostConnection,
  HostMemory,
  HostMemoryMeasure,
  HostNodeArchiveGuide,
  HostNodeStatus,
  HostSafeMode,
  PendingPluginPackage,
  PluginPointerGrant,
  PluginSystemGrant,
  PointerAuditEntry,
  PointerAuditOutcome,
  PointerScope,
  SystemControlAuditEntry,
  SystemControlAuditOutcome,
  SystemControlScope,
} from "./types.ts";

export function getPluginHostConnection(): Promise<HostConnection> {
  return invoke<HostConnection>("get_plugin_host_connection");
}

export function getPluginHostMemory(): Promise<HostMemory | null> {
  return invoke<HostMemory | null>("get_plugin_host_memory");
}

export function openPluginsFolder(): Promise<void> {
  return invoke<void>("open_plugins_folder");
}

export function exitPluginSafeMode(): Promise<boolean> {
  return invoke<boolean>("exit_plugin_safe_mode");
}

export function retryPluginHostNode(): Promise<boolean> {
  return invoke<boolean>("retry_plugin_host_node");
}

export function getPluginHostNodeArchive(): Promise<HostNodeArchiveGuide> {
  return invoke<HostNodeArchiveGuide>("get_plugin_host_node_archive");
}

export function importPluginHostNode(path: string): Promise<boolean> {
  return invoke<boolean>("import_plugin_host_node", { path });
}

export async function pickNodeArchiveFile(title?: string): Promise<string | null> {
  const picked = await open({
    multiple: false,
    directory: false,
    title,
    filters: [{ name: "Node.js", extensions: ["zip", "xz", "gz"] }],
  });
  return typeof picked === "string" ? picked : null;
}

export const BUILTIN_PLUGINS_CHANGED = "builtin-plugins-changed";

export function getBuiltinPlugins(): Promise<BuiltinPlugin[]> {
  return invoke<BuiltinPlugin[]>("get_builtin_plugins");
}

export function setBuiltinPluginEnabled(id: string, enabled: boolean): Promise<BuiltinPlugin[]> {
  return invoke<BuiltinPlugin[]>("set_builtin_plugin_enabled", { id, enabled });
}

export function setPluginTrusted(id: string, trusted: boolean): Promise<boolean> {
  return invoke<boolean>("set_plugin_trusted", { id, trusted });
}

export function setBuiltinPluginConfig(id: string, key: string, value: BuiltinConfigValue | null): Promise<BuiltinPlugin[]> {
  return invoke<BuiltinPlugin[]>("set_builtin_plugin_config", { id, key, value });
}

export function onBuiltinPluginsChanged(handler: (plugins: unknown) => void): Promise<UnlistenFn> {
  return listen<unknown>(BUILTIN_PLUGINS_CHANGED, (event) => handler(event.payload));
}

export const BUILTIN_DIAGNOSTICS_REQUEST = "builtin-diagnostics-request";
export const BUILTIN_DIAGNOSTICS_REPORT = "builtin-diagnostics-report";

export function onBuiltinDiagnosticsRequest(handler: (id: number) => void): Promise<UnlistenFn> {
  return listen<{ id?: unknown }>(BUILTIN_DIAGNOSTICS_REQUEST, (event) => {
    if (typeof event.payload?.id === "number") handler(event.payload.id);
  });
}

export function reportBuiltinDiagnostics(report: BuiltinDiagnosticsReport): Promise<void> {
  return emit(BUILTIN_DIAGNOSTICS_REPORT, report);
}

export const V2_PLUGIN_MIGRATION_CHANGED = "v2-plugin-migration-changed";

export async function getV2PluginMigration(): Promise<V2MigrationSnapshot> {
  const raw = await invoke<unknown>("get_v2_plugin_migration");
  return normalizeV2MigrationSnapshot(raw);
}

export async function dismissV2PluginMigration(target: V2MigrationDismissTarget): Promise<V2MigrationSnapshot> {
  const raw = await invoke<unknown>("dismiss_v2_plugin_migration", { target });
  return normalizeV2MigrationSnapshot(raw);
}

export function onV2PluginMigrationChanged(handler: (snapshot: V2MigrationSnapshot) => void): Promise<UnlistenFn> {
  return listen<unknown>(V2_PLUGIN_MIGRATION_CHANGED, (event) => {
    handler(normalizeV2MigrationSnapshot(event.payload));
  });
}

export const PLUGIN_PACKAGE_OPEN = "plugin-package-open";

export function takePendingPluginPackage(): Promise<PendingPluginPackage | null> {
  return invoke<PendingPluginPackage | null>("take_pending_plugin_package");
}

export function takePendingPluginPackages(): Promise<PendingPluginPackage[]> {
  return invoke<PendingPluginPackage[]>("take_pending_plugin_packages");
}

export function readPluginPackageFiles(paths: string[]): Promise<PendingPluginPackage[]> {
  return invoke<PendingPluginPackage[]>("read_plugin_package_files", { paths });
}

export async function pickPluginPackageFiles(title?: string): Promise<string[]> {
  const picked = await open({
    multiple: true,
    directory: false,
    title,
    filters: [{ name: "Fuyu Plugin", extensions: ["fuyu"] }],
  });
  if (Array.isArray(picked)) return picked.filter((item): item is string => typeof item === "string");
  return typeof picked === "string" ? [picked] : [];
}

export function onPluginPackageOpen(listener: () => void): Promise<UnlistenFn> {
  return listen(PLUGIN_PACKAGE_OPEN, () => listener());
}

export const PLUGIN_MARKET_INSTALL = "plugin-market-install-requested";

export function takePendingMarketInstall(): Promise<string | null> {
  return invoke<string | null>("take_pending_market_install");
}

export function onPluginMarketInstall(listener: () => void): Promise<UnlistenFn> {
  return listen(PLUGIN_MARKET_INSTALL, () => listener());
}

export function requestPluginBarUsage(id: number): Promise<void> {
  return emitTo("main", PLUGIN_BAR_USAGE_REQUEST, { id });
}

export function onPluginBarUsageRequest(handler: (id: number) => void): Promise<UnlistenFn> {
  return listen<{ id?: unknown }>(PLUGIN_BAR_USAGE_REQUEST, ({ payload }) => {
    if (typeof payload?.id === "number") handler(payload.id);
  });
}

export function reportPluginBarUsage(report: BarUsageReport): Promise<void> {
  return emitTo("settings", PLUGIN_BAR_USAGE_REPORT, report);
}

export function onPluginBarUsageReport(handler: (report: BarUsageReport) => void): Promise<UnlistenFn> {
  return listen<unknown>(PLUGIN_BAR_USAGE_REPORT, ({ payload }) => {
    const report = readBarUsageReport(payload);
    if (report) handler(report);
  });
}

export function requestIslandMirror(): Promise<void> {
  return emitTo("main", ISLAND_MIRROR_REQUEST, {});
}

export function onIslandMirrorRequest(handler: () => void): Promise<UnlistenFn> {
  return listen(ISLAND_MIRROR_REQUEST, () => handler());
}

export function sendIslandMirrorFrame(frame: MirrorFrame): Promise<void> {
  return emitTo("settings", ISLAND_MIRROR_FRAME, frame);
}

export function onIslandMirrorFrame(handler: (frame: MirrorFrame) => void): Promise<UnlistenFn> {
  return listen<unknown>(ISLAND_MIRROR_FRAME, ({ payload }) => {
    const frame = readMirrorFrame(payload);
    if (frame) handler(frame);
  });
}

export function requestIslandPluginPage(pluginId: string, page?: string): Promise<boolean> {
  return openIslandEntry(ISLAND_PLUGIN_PAGE_EVENT, islandPluginPageRequest(pluginId, page));
}

export function listenIslandPluginPageRequest(handler: (request: IslandPluginPageRequest) => void): Promise<UnlistenFn> {
  return listenIslandEntry(ISLAND_PLUGIN_PAGE_EVENT, (payload) => {
    const request = readIslandPluginPageRequest(payload);
    if (request) handler(request);
  });
}

const ISLAND_PLUGIN_PAGE_REFUSED_EVENT = "island-plugin-page-refused";

export function reportIslandPageRefusal(pluginId: string): Promise<void> {
  return emitTo("settings", ISLAND_PLUGIN_PAGE_REFUSED_EVENT, { pluginId });
}

export function listenIslandPageRefusals(handler: (pluginId: string) => void): Promise<UnlistenFn> {
  return listen<{ pluginId?: unknown }>(ISLAND_PLUGIN_PAGE_REFUSED_EVENT, ({ payload }) => {
    if (typeof payload?.pluginId === "string") handler(payload.pluginId);
  });
}

export const ISLAND_PLUGIN_REQUEST_EVENT = "island-plugin-request";

export function listenIslandPluginRequest(handler: (request: unknown) => void): Promise<UnlistenFn> {
  return listenIslandEntry<unknown>(ISLAND_PLUGIN_REQUEST_EVENT, handler);
}

export function requestIslandPluginSpotlight(pluginId: string): Promise<void> {
  const request: IslandSpotlightRequest = { pluginId };
  return emitTo("main", ISLAND_PLUGIN_SPOTLIGHT_EVENT, request);
}

export function listenIslandPluginSpotlight(handler: (request: IslandSpotlightRequest) => void): Promise<UnlistenFn> {
  return listen<unknown>(ISLAND_PLUGIN_SPOTLIGHT_EVENT, ({ payload }) => {
    const request = readIslandSpotlightRequest(payload);
    if (request) handler(request);
  });
}

export const PLUGIN_SYSTEM_GRANTS_CHANGED_EVENT = "system-control-plugin-grants-changed";

export function getPluginSystemGrants(): Promise<PluginSystemGrant[]> {
  return invoke<PluginSystemGrant[]>("get_plugin_system_grants");
}

export function setPluginSystemGrant(
  pluginId: string,
  scope: SystemControlScope,
  granted: boolean,
): Promise<PluginSystemGrant | null> {
  return invoke<PluginSystemGrant | null>("set_plugin_system_grant", { pluginId, scope, granted });
}

export function revokePluginSystemGrants(pluginId: string): Promise<boolean> {
  return invoke<boolean>("revoke_plugin_system_grants", { pluginId });
}

export function getPluginSystemAudit(): Promise<SystemControlAuditEntry[]> {
  return invoke<SystemControlAuditEntry[]>("get_plugin_system_audit");
}

export function listenPluginSystemGrantsChanged(
  handler: (grants: PluginSystemGrant[]) => void,
): Promise<UnlistenFn> {
  return listen<PluginSystemGrant[]>(PLUGIN_SYSTEM_GRANTS_CHANGED_EVENT, ({ payload }) => {
    handler(Array.isArray(payload) ? payload : []);
  });
}

export const PLUGIN_POINTER_GRANTS_CHANGED_EVENT = "pointer-plugin-grants-changed";
export const ACTIVE_POINTER_WATCHERS_CHANGED_EVENT = "pointer-monitor-active-changed";

export function getPluginPointerGrants(): Promise<PluginPointerGrant[]> {
  return invoke<PluginPointerGrant[]>("get_plugin_pointer_grants");
}

export function setPluginPointerGrant(
  pluginId: string,
  scope: PointerScope,
  granted: boolean,
): Promise<PluginPointerGrant | null> {
  return invoke<PluginPointerGrant | null>("set_plugin_pointer_grant", { pluginId, scope, granted });
}

export function revokePluginPointerGrants(pluginId: string): Promise<boolean> {
  return invoke<boolean>("revoke_plugin_pointer_grants", { pluginId });
}

export function getPluginPointerAudit(): Promise<PointerAuditEntry[]> {
  return invoke<PointerAuditEntry[]>("get_plugin_pointer_audit");
}

export function getActivePointerWatchers(): Promise<ActivePointerWatcher[]> {
  return invoke<ActivePointerWatcher[]>("get_active_pointer_watchers");
}

export function listenPluginPointerGrantsChanged(
  handler: (grants: PluginPointerGrant[]) => void,
): Promise<UnlistenFn> {
  return listen<PluginPointerGrant[]>(PLUGIN_POINTER_GRANTS_CHANGED_EVENT, ({ payload }) => {
    handler(Array.isArray(payload) ? payload : []);
  });
}

export function listenActivePointerWatchersChanged(
  handler: (watchers: ActivePointerWatcher[]) => void,
): Promise<UnlistenFn> {
  return listen<ActivePointerWatcher[]>(ACTIVE_POINTER_WATCHERS_CHANGED_EVENT, ({ payload }) => {
    handler(Array.isArray(payload) ? payload : []);
  });
}
