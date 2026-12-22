import { readString, removeItem, writeString } from "../storage.ts";
import {
  buildBackup,
  isBackupKey,
  switchesFromBackup,
  type BackupKey,
  type BuiltinSwitchSnapshot,
  type RestoredSwitches,
  type SettingsBackup,
} from "./backup.ts";

export type { BuiltinSwitchSnapshot, RestoredSwitches };

export type BackupSwitchBridge = {
  snapshot: () => BuiltinSwitchSnapshot | null;
  apply: (restored: RestoredSwitches) => void;
};

let switchBridge: BackupSwitchBridge | null = null;

export function registerBackupSwitches(bridge: BackupSwitchBridge | null) {
  switchBridge = bridge;
}

export function readBackupSwitchSnapshot(): BuiltinSwitchSnapshot | null {
  return switchBridge?.snapshot() ?? null;
}

export function collectBackup(now = new Date()): SettingsBackup {
  return buildBackup((key) => readString(key), now, readBackupSwitchSnapshot());
}

export const SETTINGS_FILE_SYNCED_KEY = "fuyu-settings-file-synced";

export const SETTINGS_FILE_SYNCED_KEYS_KEY = "fuyu-settings-file-synced-keys";

export function readSettingsFileSyncedKeys() {
  return readString(SETTINGS_FILE_SYNCED_KEYS_KEY);
}

export function readSettingsFileSynced() {
  return readString(SETTINGS_FILE_SYNCED_KEY);
}

export function saveSettingsFileSynced(fingerprint: string, keys: string) {
  writeString(SETTINGS_FILE_SYNCED_KEYS_KEY, keys);
  writeString(SETTINGS_FILE_SYNCED_KEY, fingerprint);
}

const ORIGINAL_KEPT_KEY = "fuyu-settings-original-kept";

export function settingsOriginalKept() {
  return readString(ORIGINAL_KEPT_KEY) === "1";
}

export function markSettingsOriginalKept() {
  writeString(ORIGINAL_KEPT_KEY, "1");
}

let ownWriteSuppressionDepth = 0;

export function withoutOwnWriteTracking<T>(fn: () => T): T {
  ownWriteSuppressionDepth += 1;
  try {
    return fn();
  } finally {
    ownWriteSuppressionDepth -= 1;
  }
}

export function watchOwnWrites(onWrite: (key: string, replaced: string | null, after: string | null) => void) {
  const prototype = Object.getPrototypeOf(window.localStorage) as Storage;
  const { setItem, removeItem: remove } = prototype;
  const reported = (storage: Storage, key: string, after: string | null, change: () => void) => {
    const name = String(key);
    if (ownWriteSuppressionDepth > 0 || storage !== window.localStorage || !isBackupKey(name)) {
      change();
      return;
    }
    const replaced = storage.getItem(name);
    change();
    onWrite(name, replaced, after);
  };
  prototype.setItem = function (this: Storage, key: string, value: string) {
    reported(this, key, String(value), () => setItem.call(this, key, value));
  };
  prototype.removeItem = function (this: Storage, key: string) {
    reported(this, key, null, () => remove.call(this, key));
  };
}

export function tellThisWindow(key: string, oldValue: string | null, newValue: string | null) {
  if (typeof window === "undefined" || typeof StorageEvent !== "function") return;
  window.dispatchEvent(new StorageEvent("storage", { key, oldValue, newValue, storageArea: window.localStorage }));
}

export function removeSettings(keys: readonly BackupKey[]) {
  for (const key of keys) {
    const oldValue = readString(key);
    if (oldValue !== null && removeItem(key)) tellThisWindow(key, oldValue, null);
  }
}

export function restoreBackup(keys: Partial<Record<BackupKey, string>>) {
  let written = 0;
  for (const [key, value] of Object.entries(keys)) {
    if (typeof value !== "string") continue;
    const oldValue = readString(key);
    if (!writeString(key, value)) continue;
    written += 1;
    tellThisWindow(key, oldValue, value);
  }
  if (written > 0 && switchBridge) {
    const restored = switchesFromBackup(keys);
    if (restored.plugins.length > 0 || restored.configs.length > 0) switchBridge.apply(restored);
  }
  return written;
}
