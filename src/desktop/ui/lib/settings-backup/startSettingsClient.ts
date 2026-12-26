import { ISLAND_SETTINGS_KEY, islandRanBefore } from "../settings/installState.ts";
import { skipOneTimeMigrations } from "../settings/storage.ts";
import { readString } from "../storage.ts";
import { confirmSettingsPutBack, keepOriginalSettings, onSettingsSyncApplied, onUpdateRollbackFailed, readSettingsFile, saveSettingsChanges } from "./api.ts";
import { createSettingsClient } from "./settingsClient.ts";
import {
  markSettingsOriginalKept,
  readSettingsFileSynced,
  readSettingsFileSyncedKeys,
  removeSettings,
  restoreBackup,
  saveSettingsFileSynced,
  settingsOriginalKept,
  watchOwnWrites,
} from "./storage.ts";

const FIRST_READ_TIMEOUT_MS = 1_500;

async function keepOriginalOnce() {
  if (settingsOriginalKept()) return;
  await keepOriginalSettings();
  markSettingsOriginalKept();
}

export function connectSettingsClient() {
  const client = createSettingsClient({
    read: readString,
    write(keys, removed) {
      if (!islandRanBefore() && keys[ISLAND_SETTINGS_KEY] !== undefined) skipOneTimeMigrations();
      restoreBackup(keys);
      removeSettings(removed);
    },
    readFile: readSettingsFile,
    save: saveSettingsChanges,
    keepOriginal: keepOriginalOnce,
    readSynced: readSettingsFileSynced,
    readSyncedKeys: readSettingsFileSyncedKeys,
    saveSynced: saveSettingsFileSynced,
    caughtUp: confirmSettingsPutBack,
  });
  watchOwnWrites(client.onOwnWrite);
  window.addEventListener("storage", client.onStorage);
  window.addEventListener("pagehide", client.flush);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) client.flush();
  });
  const listening = onSettingsSyncApplied((applied) => {
    client.onApplied(applied).catch((error: unknown) => console.error("Failed to show the synced settings", error));
  }).catch((error: unknown) => console.error("Failed to listen for synced settings", error));

  void onUpdateRollbackFailed(() => {
    import("./unfinishedRollback.ts")
      .then((module) => module.settleFailedRollbackHere())
      .catch((error: unknown) => console.error("Failed to finish going back a version", error));
  }).catch((error: unknown) => console.error("Failed to listen for a failed return to an older version", error));

  return async function catchUp() {
    const caughtUp = listening.then(() => client.start());
    await Promise.race([caughtUp, new Promise<void>((resolve) => window.setTimeout(resolve, FIRST_READ_TIMEOUT_MS))]);
  };
}
