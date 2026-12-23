import { cancelUpdateBackupRestore, prepareUpdateBackupRestore, restartIsland } from "./api.ts";
import { applySnapshot, takeSnapshot, type StorageLike } from "./localSnapshot.ts";
import { holdSettings, releaseSettings } from "./rollbackHold.ts";
import { withoutOwnWriteTracking } from "./storage.ts";
import { settingsToPutBack, wholePage } from "./wholePage.ts";

const native = { prepare: prepareUpdateBackupRestore, cancel: cancelUpdateBackupRestore, restart: restartIsland };

export async function restoreUpdateBackup(id: string, storage: StorageLike, { prepare, cancel, restart } = native) {
  const snapshot = await prepare(id, takeSnapshot(storage));
  const before = takeSnapshot(storage);
  holdSettings(storage, id);
  try {
    withoutOwnWriteTracking(() => applySnapshot(storage, wholePage(settingsToPutBack(snapshot, before), before)));
    await restart();
  } catch (error) {
    try {
      withoutOwnWriteTracking(() => applySnapshot(storage, before));
      await cancel();
    } finally {
      releaseSettings(storage);
    }
    throw error;
  }
}
