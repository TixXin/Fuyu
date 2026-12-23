import type { StorageLike } from "../../lib/settings-backup/localSnapshot.ts";
import type { UpdateChannel } from "./storage.ts";

export const ROLLBACK_UNDO_KEY = "fuyu-rollback-undo";

export type RollbackUndo = {
  from: string;
  lastCheckedAt: number | null;
  skippedVersion: string | null;
  channel: UpdateChannel | null;
  background?: UpdateChannel | null;
};

const channelOf = (value: unknown): UpdateChannel | null => (value === "stable" || value === "beta" ? value : null);

export function rememberForUndo(storage: StorageLike, undo: RollbackUndo) {
  try {
    storage.setItem(ROLLBACK_UNDO_KEY, JSON.stringify(undo));
  } catch (error) {
    console.error("Failed to remember the update settings before going back a version", error);
  }
}

export function forgetUndo(storage: StorageLike) {
  storage.removeItem(ROLLBACK_UNDO_KEY);
}

export function takeUndo(storage: StorageLike, version: string, lastCheckedAt: number | null): RollbackUndo | null {
  const stored = storage.getItem(ROLLBACK_UNDO_KEY);
  if (stored === null) return null;
  forgetUndo(storage);
  try {
    const undo = JSON.parse(stored) as Partial<RollbackUndo> | null;
    if (!undo || undo.from !== version || (undo.lastCheckedAt ?? null) !== lastCheckedAt) return null;
    return {
      from: version,
      lastCheckedAt,
      skippedVersion: typeof undo.skippedVersion === "string" ? undo.skippedVersion : null,
      channel: channelOf(undo.channel),
      ...("background" in undo ? { background: channelOf(undo.background) } : {}),
    };
  } catch {
    return null;
  }
}
