import { getVersion } from "@tauri-apps/api/app";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { DataHome } from "../../lib/settings-backup/api";
import type { UpdateChannel } from "./storage";

export function getAppVersion() {
  return getVersion();
}

export function openProjectLink(url: string) {
  return openUrl(url);
}

export function isUpdaterConfigured() {
  return invoke<boolean>("updater_configured");
}

export async function isPortableBuild() {
  const home = await invoke<Pick<DataHome, "source">>("get_data_home");
  return home.source === "portable";
}

export type UpdateInfo = { version: string; body: string | null };

export type UpdateOperation = "upgrade" | "rollback";

export type UpdateSnapshot = {
  revision: number;
  stage: "idle" | "checking" | "latest" | "available" | "downloading" | "ready" | "installing" | "done" | "error";
  operation?: UpdateOperation;
  channel: UpdateChannel | null;
  nextVersion: string;
  notes: string;
  downloaded: number;
  total: number;
  detail: string;
  lastCheckedAt: number | null;
  lastAttemptAt: number | null;
  startedAt: number;
  launchedAtStartup?: boolean;
  checkFailures: number;
  downloadSource?: string | null;
  errorKind?: "check" | "install" | null;
};

export const UPDATE_STATE_EVENT = "updater-state-changed";
export function getNativeUpdateState() {
  return invoke<UpdateSnapshot>("updater_state");
}
export function listenUpdateState(onState: (state: UpdateSnapshot) => void) {
  return listen<UpdateSnapshot>(UPDATE_STATE_EVENT, ({ payload }) => onState(payload));
}

export type DownloadEvent =
  | { event: "Started"; data: { contentLength: number | null } }
  | { event: "Progress"; data: { chunkLength: number } }
  | { event: "Finished" };

export function checkUpdate(channel: UpdateChannel) {
  return invoke<UpdateInfo | null>("updater_check", { channel });
}

export function keepUpdateChannel(channel: UpdateChannel | null) {
  return invoke<UpdateChannel | null>("updater_keep_channel", { channel });
}

export function downloadAndInstallUpdate(expectedVersion: string, expectedChannel: UpdateChannel) {
  const channel = new Channel<DownloadEvent>();
  channel.onmessage = () => {};
  return invoke<void>("updater_install", { onEvent: channel, expectedVersion, expectedChannel });
}

export function downloadUpdate(expectedVersion: string, expectedChannel: UpdateChannel) {
  return invoke<void>("updater_download", { expectedVersion, expectedChannel });
}

export function prepareRollback(targetVersion: string) {
  return invoke<void>("updater_rollback_prepare", { targetVersion });
}

export function installRollback(expectedVersion: string) {
  return invoke<void>("updater_rollback_install", { expectedVersion });
}

export type EarlierChoice = { channel: UpdateChannel | null; skippedVersion: string | null };

export function switchForRollback(earlier: EarlierChoice & { checkedAt: number | null }, toStable: boolean) {
  return invoke<void>("updater_rollback_switch", { ...earlier, toStable });
}

export function undoRollbackSwitch(askedHere: boolean) {
  return invoke<EarlierChoice | null>("updater_rollback_undo", { askedHere });
}

export function rollbackSwitchUndone() {
  return invoke<void>("updater_rollback_undone");
}

export function isNetworkMetered() {
  return invoke<boolean>("updater_metered");
}

export function notifyUpdate(version: string, title: string, body: string) {
  return invoke<boolean>("updater_notify", { version, title, body });
}

export type UpdateDiagnostics = { osVersion: string; architecture: string; workbuddyCredits: string | null };
export function getUpdateDiagnostics() {
  return invoke<UpdateDiagnostics>("updater_diagnostics");
}

export function getForegroundFullscreen() {
  return invoke<{ active: boolean; onIslandMonitor: boolean }>("get_foreground_fullscreen");
}
