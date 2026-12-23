import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { takeSnapshot } from "./localSnapshot.ts";
import type { SettingChange } from "./settingsChanges.ts";
import type { SettingsKeys } from "./settingsFile.ts";

export function saveSettingsBackup(fileName: string, content: string) {
  return invoke<string>("save_settings_backup", { fileName, content });
}

export function restartIsland() {
  return invoke<void>("restart_island");
}

export function readSettingsFile() {
  return invoke<string | null>("read_settings_file");
}

export function keepOriginalSettings() {
  return invoke<void>("keep_original_settings", { localStorage: JSON.stringify(takeSnapshot(window.localStorage)) });
}

export async function saveSettingsChanges(changes: SettingChange[], complete: boolean) {
  return (await invoke<{ keys: SettingsKeys | null }>("save_settings_changes", { changes, complete })).keys;
}

export const SETTINGS_SYNC_APPLIED_EVENT = "settings-sync-applied";

export type SettingsSyncApplied = { keys: Record<string, unknown>; previous?: Record<string, unknown>; removed?: string[] };

export function onSettingsSyncApplied(handler: (applied: SettingsSyncApplied) => void): Promise<UnlistenFn> {
  return listen<SettingsSyncApplied>(SETTINGS_SYNC_APPLIED_EVENT, (event) => handler(event.payload));
}

export const UPDATE_ROLLBACK_FAILED_EVENT = "update-rollback-failed";

export function onUpdateRollbackFailed(handler: () => void): Promise<UnlistenFn> {
  return listen<null>(UPDATE_ROLLBACK_FAILED_EVENT, () => handler());
}

export type DataHomeSource = "env" | "portable" | "pointer" | "default" | "appData";

export type DataHome = { home: string; defaultHome: string; source: DataHomeSource; portableBlocked?: string | null };

export function getDataHome() {
  return invoke<DataHome>("get_data_home");
}

export function setDataHome(path: string | null) {
  return invoke<string>("set_data_home", { path });
}

export function revealFolder(path: string) {
  return revealItemInDir(path);
}

export function revealBackup(path: string) {
  return revealItemInDir(path);
}

export async function pickFolder(title?: string) {
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export type UpdateBackup = {
  id: string;
  fromVersion: string;
  toVersion: string;
  createdAt: number;
  size: number;
  files: number;
  skipped: string[];
};

export type UpdateBackupList = {
  backups: UpdateBackup[];
  brokenFiles: string[];
  pendingRestore: string | null;
};

export function backupBeforeUpdate(toVersion: string, keepId: string | null = null) {
  const localStorage = JSON.stringify(takeSnapshot(window.localStorage));
  return invoke<UpdateBackup>("update_backup_create", { toVersion, localStorage, keepId });
}

export function listUpdateBackups() {
  return invoke<UpdateBackupList>("update_backup_list");
}

export function prepareUpdateBackupRestore(id: string, current: Record<string, string>) {
  return invoke<Record<string, string>>("update_backup_restore", { id, localStorage: JSON.stringify(current) });
}

export function prepareUpdateRollback(id: string, toVersion: string, current: Record<string, string>) {
  const rollback = { toVersion, localStorage: JSON.stringify(current) };
  return invoke<Record<string, string>>("update_backup_restore", { id, rollback });
}

export type UpdateRollbackState = {
  pending: boolean;
  unfinished: {
    toVersion: string;
    localStorage: Record<string, string> | null;
    outdated?: boolean;
    putInPlace?: Record<string, string>;
  } | null;
};

export function readUpdateRollbackState() {
  return invoke<UpdateRollbackState>("update_backup_rollback_state");
}

export function sayPageWasNotPutBack() {
  return invoke<void>("update_backup_page_not_put_back");
}

export function confirmSettingsPutBack() {
  return invoke<void>("update_backup_confirm_put_back");
}

export function cancelUpdateBackupRestore() {
  return invoke<void>("update_backup_cancel_restore");
}
