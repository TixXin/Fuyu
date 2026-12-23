import { isNativeError } from "../../i18n/nativeError.ts";
import { isTauri } from "@tauri-apps/api/core";
import {
  checkUpdate, downloadAndInstallUpdate, downloadUpdate, getAppVersion, getNativeUpdateState, installRollback,
  isNetworkMetered, isPortableBuild, isUpdaterConfigured, keepUpdateChannel, listenUpdateState, notifyUpdate, prepareRollback,
  type UpdateOperation, type UpdateSnapshot,
} from "./api";
import { backupBeforeUpdate, cancelUpdateBackupRestore, prepareUpdateRollback } from "../../lib/settings-backup/api";
import { applySnapshot, takeSnapshot } from "../../lib/settings-backup/localSnapshot.ts";
import { holdSettings, releaseSettings, settingsHeld } from "../../lib/settings-backup/rollbackHold.ts";
import { withoutOwnWriteTracking } from "../../lib/settings-backup/storage.ts";
import { nextUpdateCheckAt } from "./checkSchedule";
import { canRollbackTo, mergeRollbackPreferences } from "./rollback.ts";
import { forgetUndo, rememberForUndo, takeUndo, type RollbackUndo } from "./rollbackUndo.ts";
import {
  CHANNEL_KEY, UPDATE_PREFERENCES_KEY, loadUpdateChannel, loadUpdatePreferences,
  normalizeCheckInterval, pickedUpdateChannel, saveUpdateChannel, saveUpdatePreferences,
  type AutoUpdateMode, type UpdateChannel, type UpdatePreferences, type UpdateReminderMode,
} from "./storage";

export type UpdateStage = UpdateSnapshot["stage"] | "disabled";
export type UpdateState = Omit<UpdateSnapshot, "stage" | "channel" | "operation"> & UpdatePreferences & {
  stage: UpdateStage;
  operation: UpdateOperation;
  version: string;
  portable: boolean;
  channel: UpdateChannel;
  nextCheckAt: number | null;
  notificationUnavailable: boolean;
  commandError: unknown;
  backupFailed: string | null;
};

let state: UpdateState = {
  ...loadUpdatePreferences(), revision: -1, stage: "idle", operation: "upgrade", version: "", portable: false, channel: "stable",
  nextVersion: "", notes: "", downloaded: 0, total: 0, detail: "",
  lastAttemptAt: null, startedAt: 0, checkFailures: 0, nextCheckAt: null,
  notificationUnavailable: false, commandError: null, backupFailed: null,
};
const listeners = new Set<() => void>();
const SETTINGS_FILE_REMADE_MS = 5_000;
let ready: Promise<void> | null = null;
let commandRunning = false;
let disposed = false;
let stopNativeListener: (() => void) | undefined;

function setState(patch: Partial<UpdateState>) {
  const next = { ...state, ...patch };
  state = { ...next, nextCheckAt: nextUpdateCheckAt(next) };
  for (const listener of listeners) listener();
}

export function subscribeToUpdate(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
export function getUpdateState() { return state; }

export function reminderVersion(current: UpdateState) {
  return current.operation !== "rollback" && current.nextVersion && current.nextVersion !== current.skippedVersion
    && !["downloading", "installing", "done", "disabled"].includes(current.stage)
    ? current.nextVersion : null;
}

function busy(stage: UpdateStage) {
  return stage === "checking" || stage === "downloading" || stage === "installing";
}

export function applyUpdateSnapshot(snapshot: UpdateSnapshot) {
  if (disposed || snapshot.revision <= state.revision) return;
  undoUnfinishedRollback(snapshot);
  const preferences = loadUpdatePreferences();
  if (snapshot.lastCheckedAt !== null && preferences.lastCheckedAt !== snapshot.lastCheckedAt) {
    saveUpdatePreferences({ lastCheckedAt: snapshot.lastCheckedAt });
  }
  setState({
    ...snapshot,
    operation: snapshot.operation ?? "upgrade",
    channel: snapshot.channel ?? loadUpdateChannel(state.version),
    lastCheckedAt: snapshot.lastCheckedAt ?? preferences.lastCheckedAt,
    commandError: null,
  });
}

function initialize() {
  ready ??= loadBuildInfo();
  return ready;
}

async function loadBuildInfo() {
  reloadPreferences();
  if (!isTauri()) { setState({ stage: "disabled" }); return; }
  try {
    const [version, configured, portable] = await Promise.all([getAppVersion(), isUpdaterConfigured(), isPortableBuild().catch(() => false)]);
    setState({ version, portable, channel: loadUpdateChannel(version), stage: configured ? state.stage : "disabled" });
    if (!configured) return;
    const unlisten = await listenUpdateState(applyUpdateSnapshot);
    if (disposed) { unlisten(); return; }
    stopNativeListener = unlisten;
    applyUpdateSnapshot(await getNativeUpdateState());
    void tellBackgroundThePickedChannel();
  } catch (error) {
    setState({ stage: "error", commandError: error });
  }
}

function undoUnfinishedRollback(snapshot: UpdateSnapshot) {
  const underWay = snapshot.operation === "rollback" && ["downloading", "ready", "installing", "done"].includes(snapshot.stage);
  if (commandRunning || underWay || !state.version) return;
  const undo = takeUndo(window.localStorage, state.version, loadUpdatePreferences().lastCheckedAt);
  if (!undo) return;
  saveUpdatePreferences({ skippedVersion: undo.skippedVersion });
  if (undo.channel === null) window.localStorage.removeItem(CHANNEL_KEY);
  else saveUpdateChannel(undo.channel);
  if (undo.background !== undefined) {
    void keepUpdateChannel(undo.background).catch((error: unknown) => console.error("Failed to put the update channel back", error));
  }
  reloadPreferences();
}

async function tellBackgroundThePickedChannel(retry = true) {
  const picked = pickedUpdateChannel();
  if (disposed || picked === null || settingsHeld((key) => window.localStorage.getItem(key))) return;
  try {
    await keepUpdateChannel(picked);
  } catch (error) {
    console.error("Failed to keep the update channel for the background check", error);
    if (retry) window.setTimeout(() => void tellBackgroundThePickedChannel(false), SETTINGS_FILE_REMADE_MS);
  }
}

async function keepStableForTheOlderVersion(undo: RollbackUndo) {
  try {
    const before = await keepUpdateChannel("stable");
    rememberForUndo(window.localStorage, { ...undo, background: before });
    return () => keepUpdateChannel(before);
  } catch (error) {
    console.error("Failed to keep the stable channel for the older version", error);
    return null;
  }
}

export function reloadPreferences() {
  const preferences = loadUpdatePreferences();
  setState({ ...preferences, channel: loadUpdateChannel(state.version) });
}

export async function checkOnFirstVisit() {
  await initialize();
  if (state.stage === "idle" && state.nextCheckAt !== null && state.nextCheckAt <= Date.now()) await checkForUpdate();
}

export async function checkInBackground() {
  await initialize();
  reloadPreferences();
  if (state.nextCheckAt === null || state.nextCheckAt > Date.now()) return false;
  return checkForUpdate();
}

function isBusyError(error: unknown) {
  return isNativeError(error) && error.code === "updater.busy";
}

export async function checkForUpdate(requestedChannel?: UpdateChannel) {
  await initialize();
  const channel = requestedChannel ?? loadUpdateChannel(state.version);
  if (commandRunning || busy(state.stage) || ["disabled", "done"].includes(state.stage)) return false;
  commandRunning = true;
  setState({ commandError: null });
  let success = false;
  let failure: unknown = null;
  try {
    await checkUpdate(channel);
    success = true;
  } catch (error) { failure = error; }
  try { applyUpdateSnapshot(await getNativeUpdateState()); }
  catch (error) {
    setState({ stage: "error", startedAt: state.startedAt || Date.now(), lastAttemptAt: Date.now(), checkFailures: state.checkFailures + 1 });
    failure ??= error;
  }
  commandRunning = false;
  if (failure && !busy(state.stage) && !isBusyError(failure)) setState({ commandError: failure });
  return success;
}

export async function setUpdateChannel(channel: UpdateChannel) {
  await initialize();
  if (busy(state.stage) || commandRunning || channel === state.channel) return;
  if (await checkForUpdate(channel)) {
    saveUpdateChannel(channel);
    setState({ channel });
  }
}

export function setAutoCheck(autoCheck: boolean) {
  setState(saveUpdatePreferences({ autoCheck }));
}
export function setCheckInterval(hours: number) {
  setState(saveUpdatePreferences({ checkIntervalHours: normalizeCheckInterval(hours) }));
}
export function setReminderMode(reminderMode: UpdateReminderMode) {
  setState(saveUpdatePreferences({ reminderMode, notificationUnavailable: false }));
}
export function skipVersion(version: string | null) {
  setState(saveUpdatePreferences({ skippedVersion: version }));
}
export function setAutoUpdate(autoUpdate: AutoUpdateMode) {
  setState(saveUpdatePreferences({ autoUpdate }));
}

const downloadTried = new Set<string>();
let backgroundDownloadRunning = false;

export async function downloadInBackground() {
  if (backgroundDownloadRunning) return false;
  backgroundDownloadRunning = true;
  try {
    return await downloadOnce();
  } finally {
    backgroundDownloadRunning = false;
  }
}

async function downloadOnce() {
  await initialize();
  reloadPreferences();
  const version = state.nextVersion;
  const key = `${state.channel}:${version}`;
  if (state.portable || state.operation === "rollback" || state.autoUpdate === "off" || state.stage !== "available" || !version || version === state.skippedVersion
    || commandRunning || downloadTried.has(key)) return false;
  if (await isNetworkMetered().catch(() => false)) return false;
  downloadTried.add(key);
  try {
    await downloadUpdate(version, state.channel);
  } catch {
  }
  try { applyUpdateSnapshot(await getNativeUpdateState()); } catch {}
  return getUpdateState().stage === "ready";
}

export async function notifyAvailableUpdate(title: string, body: (version: string) => string) {
  reloadPreferences();
  const version = reminderVersion(state);
  const key = `${state.channel}:${version}`;
  if (!state.autoCheck || state.reminderMode !== "notification" || !version || state.lastNotifiedKey === key) return;
  const shown = await notifyUpdate(version, title, body(version)).catch(() => false);
  if (shown) setState(saveUpdatePreferences({ lastNotifiedKey: key, notificationUnavailable: false }));
  else setState(saveUpdatePreferences({ notificationUnavailable: true }));
}

export async function installUpdate(expectedVersion?: string, expectedChannel?: UpdateChannel, options: { skipBackup?: boolean } = {}) {
  await initialize();
  if (state.portable || state.operation === "rollback" || !state.nextVersion || busy(state.stage) || commandRunning || state.stage === "done") return;
  commandRunning = true;
  const nextVersion = expectedVersion ?? state.nextVersion;
  const channel = expectedChannel ?? state.channel;
  setState({ commandError: null, backupFailed: null });
  if (!options.skipBackup) {
    try { await backupBeforeUpdate(nextVersion); }
    catch (error) {
      commandRunning = false;
      setState({ commandError: error, backupFailed: nextVersion });
      return;
    }
  }
  let failure: unknown = null;
  try { await downloadAndInstallUpdate(nextVersion, channel); }
  catch (error) { failure = error; }
  try { applyUpdateSnapshot(await getNativeUpdateState()); }
  catch (error) { failure ??= error; }
  commandRunning = false;
  if (failure && !busy(state.stage) && !isBusyError(failure)) setState({ commandError: failure });
}

export type RollbackOptions = {
  restoreBackupId?: string | null;
  switchToStable?: boolean;
  skipBackup?: boolean;
};

export async function rollbackToVersion(targetVersion: string, options: RollbackOptions = {}) {
  await initialize();
  if (state.portable || state.stage === "disabled" || state.stage === "done" || busy(state.stage) || commandRunning) return false;
  if (!canRollbackTo(targetVersion, state.version)) return false;
  commandRunning = true;
  const currentVersion = state.version;
  setState({ commandError: null, backupFailed: null });
  if (!options.skipBackup) {
    try {
      await backupBeforeUpdate(targetVersion, options.restoreBackupId ?? null);
    } catch (error) {
      commandRunning = false;
      setState({ commandError: error, backupFailed: targetVersion });
      return false;
    }
  }
  let failure: unknown = null;
  let succeeded = false;
  let before: Record<string, string> | null = null;
  let restorePending = false;
  let putChannelBack: (() => Promise<unknown>) | null = null;
  try {
    await prepareRollback(targetVersion);
    before = takeSnapshot(window.localStorage);
    const switchToStable = options.switchToStable === true;
    if (options.restoreBackupId) {
      restorePending = true;
      const snapshot = await prepareUpdateRollback(options.restoreBackupId, targetVersion, before);
      const merged = mergeRollbackPreferences(snapshot, {
        targetVersion,
        skipVersion: currentVersion,
        switchToStable,
        lastCheckedAt: state.lastCheckedAt,
      });
      holdSettings(window.localStorage, targetVersion);
      withoutOwnWriteTracking(() => applySnapshot(window.localStorage, merged));
    } else {
      await cancelUpdateBackupRestore();
      const { skippedVersion, lastCheckedAt } = loadUpdatePreferences();
      const undo = { from: currentVersion, lastCheckedAt, skippedVersion, channel: pickedUpdateChannel() };
      rememberForUndo(window.localStorage, undo);
      saveUpdatePreferences({ skippedVersion: currentVersion });
      if (switchToStable) {
        putChannelBack = await keepStableForTheOlderVersion(undo);
        saveUpdateChannel("stable");
      }
    }
    reloadPreferences();
    await installRollback(targetVersion);
    succeeded = true;
  } catch (error) {
    failure = error;
    const settings = before;
    if (settings) {
      const putBack = () => applySnapshot(window.localStorage, settings);
      if (restorePending) withoutOwnWriteTracking(putBack);
      else putBack();
      forgetUndo(window.localStorage);
      reloadPreferences();
    }
    if (putChannelBack) {
      try { await putChannelBack(); }
      catch (channelError) { console.error("Failed to put the update channel back", channelError); }
    }
    if (restorePending) {
      try { await cancelUpdateBackupRestore(); }
      catch (cancelError) { failure = cancelError; }
      releaseSettings(window.localStorage);
    }
  }
  try {
    applyUpdateSnapshot(await getNativeUpdateState());
  } catch (error) {
    failure ??= error;
  }
  commandRunning = false;
  if (failure && !busy(state.stage) && !isBusyError(failure)) setState({ commandError: failure });
  return succeeded;
}

function syncPreferences(event: StorageEvent) {
  if (event.key === null || event.key === UPDATE_PREFERENCES_KEY || event.key === CHANNEL_KEY) reloadPreferences();
}
function dispose() {
  disposed = true;
  stopNativeListener?.();
  window.removeEventListener("storage", syncPreferences);
  window.removeEventListener("pagehide", dispose);
}
if (typeof window !== "undefined") {
  window.addEventListener("storage", syncPreferences);
  window.addEventListener("pagehide", dispose);
}
void initialize();
