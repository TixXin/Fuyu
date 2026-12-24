import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ISLAND_GLASS_STATUS_EVENT, ISLAND_GLASS_STATUS_REQUEST_EVENT, type IslandGlassStatus } from "../island/glassStatus";
import type { ProcessUsage } from "./appUsage";
import type { SettingsLayout } from "./island-first/storage";
import { requestSettingsFocus, type MarketFocusTarget, type SettingsFocusSection } from "./storage";

export function settingsWindowOpening(section?: SettingsFocusSection, bundle?: string, market?: MarketFocusTarget): Promise<void> {
  if (section) {
    requestSettingsFocus(section, undefined, undefined, bundle, market);
  }

  return invoke<void>("open_settings_window").catch((error) => {
    console.error("Failed to open settings window", error);
  });
}

export function openSettingsWindow(section?: SettingsFocusSection, market?: MarketFocusTarget) {
  void settingsWindowOpening(section, market?.bundle, market);
}

export function openPluginSettingsWindow(plugin: string): Promise<void> {
  requestSettingsFocus("pluginsV3", plugin);
  return invoke<void>("open_settings_window");
}

export function showSettingsWindow() {
  return invoke("show_settings_window");
}

export function setSettingsWindowLayout(layout: SettingsLayout, animate: boolean, defaultSize?: { width: number; height: number }) {
  return invoke<void>("set_settings_window_layout", defaultSize ? { layout, animate, defaultSize } : { layout, animate });
}

const SETTINGS_WINDOW_REOPENED_EVENT = "settings-window-reopened";

export function listenSettingsWindowReopened(onReopened: () => void) {
  return listen(SETTINGS_WINDOW_REOPENED_EVENT, onReopened);
}

export type DevPriority = "releaseFirst" | "devFirst";

export type DevPriorityState = { priority: DevPriority; yielding: boolean; releaseRunning: boolean; releaseYields?: boolean };

const DEV_PRIORITY_CHANGED_EVENT = "dev-priority-changed";

export function readDevPriority() {
  return invoke<DevPriorityState | null>("get_dev_priority");
}

export function saveDevPriority(priority: DevPriority) {
  return invoke<DevPriorityState | null>("set_dev_priority", { priority });
}

export function listenDevPriorityChanged(onState: (state: DevPriorityState) => void) {
  return listen<DevPriorityState>(DEV_PRIORITY_CHANGED_EVENT, ({ payload }) => onState(payload));
}

export function readLaunchAtStartup() {
  return invoke<boolean>("get_launch_at_startup");
}

export function saveLaunchAtStartup(enabled: boolean) {
  return invoke("set_launch_at_startup", { enabled });
}

export function quitIsland() {
  return invoke<void>("quit_island");
}

export function readTrayIconVisible() {
  return invoke<boolean>("get_tray_icon_visible");
}

export function saveTrayIconVisible(visible: boolean) {
  return invoke<void>("set_tray_icon_visible", { visible });
}

export type DesktopForms = { island: boolean; notificationsAllowed: boolean };

const DESKTOP_FORMS_CHANGED_EVENT = "desktop-forms-changed";

export function readDesktopForms() {
  return invoke<DesktopForms | null>("get_desktop_forms");
}

export function saveIslandEnabled(enabled: boolean) {
  return invoke<void>("set_island_enabled", { enabled });
}

export function requestNotificationAccess() {
  return invoke<boolean>("request_notification_access");
}

export function listenDesktopFormsChanged(onIsland: (island: boolean) => void) {
  return listen<{ island: boolean }>(DESKTOP_FORMS_CHANGED_EVENT, ({ payload }) => onIsland(payload.island));
}

export type CrashLogsHome = {
  home: string;
  crashLog?: string | null;
  latestCrashAtMs?: number | null;
  newCrash?: { atMs: number; log: string } | null;
};

export function readCrashLogsHome() {
  return invoke<CrashLogsHome>("get_data_home");
}

export function revealCrashLogPath(path: string) {
  return revealItemInDir(path);
}

export type WebviewGpuMode = "auto" | "warp";

export type WebviewGpuState = {
  supported: boolean;
  configuredMode: WebviewGpuMode;
  activeMode: WebviewGpuMode;
  autoEnabled: boolean;
  autoReason: string | null;
  restartRequired: boolean;
  gpuUnstable: boolean;
};

export function readWebviewGpuState() {
  return invoke<WebviewGpuState>("get_webview_gpu_state");
}

export function setWebviewGpuMode(mode: WebviewGpuMode) {
  return invoke<WebviewGpuState>("set_webview_gpu_mode", { mode });
}

export function clearWebviewGpuCacheAndRestart() {
  return invoke<void>("clear_webview_gpu_cache_and_restart");
}

export function listenIslandGlassStatus(onStatus: (status: IslandGlassStatus) => void) {
  return listen<IslandGlassStatus>(ISLAND_GLASS_STATUS_EVENT, ({ payload }) => onStatus(payload));
}

export function requestIslandGlassStatus() {
  return emit(ISLAND_GLASS_STATUS_REQUEST_EVENT);
}

export type NetworkProxyMode = "system" | "manual" | "direct";
export type NetworkProxyScheme = "http" | "socks5";

export type NetworkProxyView = {
  mode: NetworkProxyMode;
  scheme: NetworkProxyScheme;
  host: string;
  port: number | null;
  username: string;
  hasPassword: boolean;
  bypass: string;
  systemProxy: string | null;
  systemPac: string | null;
  systemWpad: boolean;
};

export type SaveNetworkProxyInput = {
  mode: NetworkProxyMode;
  scheme: NetworkProxyScheme;
  host: string;
  port: number | null;
  username: string;
  password: string | null;
  bypass: string;
};

export type NetworkProxyTestResult = {
  ok: boolean;
  latencyMs: number;
  target: string;
  via: string | null;
};

export function readNetworkProxy() {
  return invoke<NetworkProxyView>("get_network_proxy");
}

export function saveNetworkProxy(input: SaveNetworkProxyInput) {
  return invoke<NetworkProxyView>("save_network_proxy", { input });
}

export function testNetworkProxy(input: SaveNetworkProxyInput) {
  return invoke<NetworkProxyTestResult>("test_network_proxy", { input });
}

export type GithubMirrorMode = "auto" | "fixed";

export type GithubMirrorSiteView = {
  id: string;
  prefix: string;
  direct: boolean;
  ok: boolean | null;
  latencyMs: number | null;
  status: number | null;
  error: string | null;
  checkedAt: number | null;
};

export type GithubMirrorsView = {
  enabled: boolean;
  mode: GithubMirrorMode;
  fixedId: string | null;
  order: string[];
  sites: GithubMirrorSiteView[];
};

export type SaveGithubMirrorsInput = {
  enabled: boolean;
  mode: GithubMirrorMode;
  fixedId: string | null;
};

export function readGithubMirrors() {
  return invoke<GithubMirrorsView>("get_github_mirrors");
}

export function saveGithubMirrors(input: SaveGithubMirrorsInput) {
  return invoke<GithubMirrorsView>("save_github_mirrors", { input });
}

export function probeGithubMirrors() {
  return invoke<GithubMirrorsView>("probe_github_mirrors");
}

export type RecentApp = { process: string; name: string };

export function getRecentForegroundApps() {
  return invoke<RecentApp[]>("get_recent_foreground_apps");
}

export function getRunningApps() {
  return invoke<RecentApp[]>("get_running_apps");
}

export function getAppUsage() {
  return invoke<ProcessUsage[]>("get_app_usage");
}
