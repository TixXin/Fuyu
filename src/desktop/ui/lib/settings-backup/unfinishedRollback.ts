import { readUpdateRollbackState } from "./api.ts";
import { applySnapshot, type StorageLike } from "./localSnapshot.ts";
import { releaseSettings, ROLLBACK_HOLD_KEY, settingsHeld } from "./rollbackHold.ts";
import { withoutOwnWriteTracking } from "./storage.ts";

const ANSWER_TIMEOUT_MS = 1_500;
const ASKING_PAGE_SETTLES_MS = 1_000;

export async function settleRollback(storage: StorageLike, readState: typeof readUpdateRollbackState): Promise<boolean> {
  const held = () => settingsHeld((key) => storage.getItem(key));
  if (!held()) return false;
  let state;
  try {
    state = await readState();
  } catch (error) {
    console.error("Failed to ask whether going back a version finished", error);
    releaseSettings(storage);
    return false;
  }
  if (state.pending || !held()) return false;
  const kept = state.unfinished?.toVersion === storage.getItem(ROLLBACK_HOLD_KEY) ? state.unfinished?.localStorage : null;
  if (kept) withoutOwnWriteTracking(() => applySnapshot(storage, kept));
  releaseSettings(storage);
  return Boolean(kept);
}

export async function settleFailedRollback(
  storage: StorageLike,
  readState: typeof readUpdateRollbackState,
  letTheAskingPageSettle: () => Promise<void>,
  reload: () => void,
) {
  if (!settingsHeld((key) => storage.getItem(key))) return;
  await letTheAskingPageSettle();
  if (await settleRollback(storage, readState)) reload();
}

export function settleFailedRollbackHere() {
  return settleFailedRollback(
    window.localStorage,
    readUpdateRollbackState,
    () => new Promise((resolve) => window.setTimeout(resolve, ASKING_PAGE_SETTLES_MS)),
    () => window.location.reload(),
  );
}

export async function settleRollbackAtStartup() {
  const settling = settleRollback(window.localStorage, readUpdateRollbackState);
  const late = await Promise.race([
    settling.then(() => false),
    new Promise<boolean>((resolve) => window.setTimeout(() => resolve(true), ANSWER_TIMEOUT_MS)),
  ]);
  if (late) {
    void settling.then((putBack) => {
      if (putBack) window.location.reload();
    });
  }
}
