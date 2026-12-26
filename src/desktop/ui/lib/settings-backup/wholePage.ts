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

const KEPT_WHEN_MISSING_FROM_SETTINGS_ONLY: readonly string[] = ["fuyu-daily-widgets"];

export function wholePage(snapshot: Record<string, string>, current: Record<string, string>, next = snapshot) {
  if (!holdsOnlySettings(snapshot)) return next;
  const keep = (key: string) =>
    isSnapshotKey(key)
    && !KEYS_TIED_TO_SETTINGS.includes(key)
    && (!isBackupKey(key) || (KEPT_WHEN_MISSING_FROM_SETTINGS_ONLY.includes(key) && snapshot[key] === undefined));
  const leftOut = Object.entries(current).filter(([key]) => keep(key));
  return { ...Object.fromEntries(leftOut), ...next };
}
