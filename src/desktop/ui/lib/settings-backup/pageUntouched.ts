import { isBackupKey } from "./backup.ts";
import { isSnapshotKey, takeSnapshot, type StorageLike } from "./localSnapshot.ts";
import { KEYS_TIED_TO_SETTINGS } from "./wholePage.ts";

const UPDATE_CHANNEL_KEY = "fuyu-update-channel";
const MIGRATION_MARK = /-v\d+$/;

const NOTED_BY_FUYU_ITSELF: ReadonlySet<string> = new Set([
  ...KEYS_TIED_TO_SETTINGS,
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
  "fuyu-onboarding-guide-version",
  "fuyu-onboarding-bundle",
  "fuyu-onboarding-original",
  "fuyu-settings-whats-new",
  "fuyu-first-hints",
  "fuyu-unread-item-tip",
  "fuyu-last-page",
  "fuyu-integration-health-dismissed",
  "fuyu-permission-recheck",
]);

const USER_ACTIVITY_KEYS: ReadonlySet<string> = new Set(["fuyu-daily-widgets"]);

function holdsWhatTheUserDid(key: string) {
  return isSnapshotKey(key) && (!isBackupKey(key) || USER_ACTIVITY_KEYS.has(key)) && !NOTED_BY_FUYU_ITSELF.has(key) && !MIGRATION_MARK.test(key);
}

function sameValue(left: string | undefined, right: string | undefined) {
  const nothing = (value: string | undefined) => value === undefined || value === "{}" || value === "[]";
  return left === right || (nothing(left) && nothing(right));
}

export function pageUntouchedSince(storage: StorageLike, putInPlace: Record<string, string>, mayBeSwitchedToStable: boolean) {
  const now = takeSnapshot(storage);
  const keys = new Set([...Object.keys(now), ...Object.keys(putInPlace)].filter(holdsWhatTheUserDid));
  const switched = (key: string) => mayBeSwitchedToStable && key === UPDATE_CHANNEL_KEY && now[key] === "stable";
  return [...keys].every((key) => sameValue(now[key], putInPlace[key]) || switched(key));
}
