import { isBackupKey } from "./backup.ts";
import { isSnapshotKey, takeSnapshot, type StorageLike } from "./localSnapshot.ts";
import { SETTINGS_FILE_SYNCED_KEY, SETTINGS_FILE_SYNCED_KEYS_KEY } from "./storage.ts";

const UPDATE_CHANNEL_KEY = "fuyu-update-channel";
const MIGRATION_MARK = /-v\d+$/;

const NOTED_BY_FUYU_ITSELF: ReadonlySet<string> = new Set([
  SETTINGS_FILE_SYNCED_KEY,
  SETTINGS_FILE_SYNCED_KEYS_KEY,
  "fuyu-settings-original-kept",
  "fuyu-legacy-switches",
  "fuyu-builtin-switches-cache",
  "fuyu-battery-history",
  "fuyu-collapsed-overflow",
  "fuyu-agent-tide",
  "fuyu-agent-seen-turns",
  "fuyu-music-last-played",
  "fuyu-todo-reminder-seen",
  "fuyu-calendar-eve-reminded",
  "fuyu-reset-credit-reminders",
  "fuyu-plugin-notice-senders",
  "fuyu-market-plugins-local",
  "fuyu-actions-local",
  "fuyu-plugin-storage-local",
]);

function holdsWhatTheUserDid(key: string) {
  return isSnapshotKey(key) && !isBackupKey(key) && !NOTED_BY_FUYU_ITSELF.has(key) && !MIGRATION_MARK.test(key);
}

export function pageUntouchedSince(storage: StorageLike, putInPlace: Record<string, string>) {
  const now = takeSnapshot(storage);
  const keys = new Set([...Object.keys(now), ...Object.keys(putInPlace)].filter(holdsWhatTheUserDid));
  return [...keys].every((key) => now[key] === putInPlace[key] || (key === UPDATE_CHANNEL_KEY && now[key] === "stable"));
}
