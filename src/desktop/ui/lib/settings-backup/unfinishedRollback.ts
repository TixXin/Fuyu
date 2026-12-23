import { dropOutdatedRollback, readUpdateRollbackState } from "./api.ts";
import { applySnapshot, type StorageLike } from "./localSnapshot.ts";
import { pageUntouchedSince } from "./pageUntouched.ts";
import { releaseSettings, ROLLBACK_HOLD_KEY, settingsHeld } from "./rollbackHold.ts";
import { withoutOwnWriteTracking } from "./storage.ts";

const ANSWER_TIMEOUT_MS = 1_500;
const ISLAND_WAITS_MS = 1_000;
const OTHER_WINDOWS_WAIT_MS = 3_000;
const WINDOWS_WITH_UNSAVED_WORK: readonly string[] = ["screenshot", "pin"];

const native = { readState: readUpdateRollbackState, dropOutdated: dropOutdatedRollback };

export function waitBeforeSettling(windowKind: string | null) {
  if (windowKind === null) return ISLAND_WAITS_MS;
  return WINDOWS_WITH_UNSAVED_WORK.includes(windowKind) ? null : OTHER_WINDOWS_WAIT_MS;
}

export async function settleRollback(storage: StorageLike, { readState, dropOutdated } = native): Promise<boolean> {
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
  const unfinished = state.unfinished?.toVersion === storage.getItem(ROLLBACK_HOLD_KEY) ? state.unfinished : null;
  const usedSince = unfinished?.outdated === true && !(unfinished.putInPlace && pageUntouchedSince(storage, unfinished.putInPlace));
  const kept = usedSince ? null : unfinished?.localStorage;
  if (kept) withoutOwnWriteTracking(() => applySnapshot(storage, kept));
  releaseSettings(storage);
  if (usedSince) {
    await dropOutdated().catch((error: unknown) => console.error("Failed to say that the page data was left alone", error));
  }
  return Boolean(kept);
}

export async function settleFailedRollback(
  storage: StorageLike,
  asked: typeof native,
  letTheAskingPageSettle: () => Promise<void>,
  reload: () => void,
) {
  if (!settingsHeld((key) => storage.getItem(key))) return;
  await letTheAskingPageSettle();
  if (await settleRollback(storage, asked)) reload();
}

export async function settleFailedRollbackHere() {
  const wait = waitBeforeSettling(new URLSearchParams(window.location.search).get("window"));
  if (wait === null) return;
  await settleFailedRollback(
    window.localStorage,
    native,
    () => new Promise((resolve) => window.setTimeout(resolve, wait)),
    () => window.location.reload(),
  );
}

export async function settleRollbackAtStartup() {
  const settling = settleRollback(window.localStorage);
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
