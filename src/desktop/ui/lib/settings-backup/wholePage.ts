import { isBackupKey } from "./backup.ts";
import { isSnapshotKey } from "./localSnapshot.ts";
import { SETTINGS_FILE_SYNCED_KEY, SETTINGS_FILE_SYNCED_KEYS_KEY } from "./storage.ts";

export const KEYS_TIED_TO_SETTINGS: readonly string[] = [
  SETTINGS_FILE_SYNCED_KEY,
  SETTINGS_FILE_SYNCED_KEYS_KEY,
  "fuyu-actions-local",
  "fuyu-plugin-storage-local",
  "fuyu-market-plugins-local",
];

export function holdsOnlySettings(snapshot: Record<string, string>) {
  return snapshot[SETTINGS_FILE_SYNCED_KEY] === undefined;
}

export function settingsToPutBack(snapshot: Record<string, string>, current: Record<string, string>) {
  return holdsOnlySettings(snapshot) && !Object.keys(snapshot).some(isBackupKey) ? current : snapshot;
}

export function wholePage(snapshot: Record<string, string>, current: Record<string, string>, next = snapshot) {
  if (!holdsOnlySettings(snapshot)) return next;
  const leftOut = Object.entries(current).filter(([key]) => isSnapshotKey(key) && !isBackupKey(key) && !KEYS_TIED_TO_SETTINGS.includes(key));
  return { ...Object.fromEntries(leftOut), ...next };
}
