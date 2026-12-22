import type { StorageLike } from "./localSnapshot.ts";
import { tellThisWindow } from "./storage.ts";

export const ROLLBACK_HOLD_KEY = "fuyu-rollback-started";

export function settingsHeld(read: (key: string) => string | null) {
  return read(ROLLBACK_HOLD_KEY) !== null;
}

export function holdSettings(storage: StorageLike, targetVersion: string) {
  try {
    storage.setItem(ROLLBACK_HOLD_KEY, targetVersion);
  } catch (error) {
    console.error("Failed to hold the settings while going back a version", error);
  }
}

export function releaseSettings(storage: StorageLike) {
  const held = storage.getItem(ROLLBACK_HOLD_KEY);
  if (held === null) return;
  storage.removeItem(ROLLBACK_HOLD_KEY);
  tellThisWindow(ROLLBACK_HOLD_KEY, held, null);
}
