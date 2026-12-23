import { readUpdateRollbackState, sayPageWasNotPutBack, type UpdateRollbackState } from "./api.ts";
import { applySnapshot, type StorageLike } from "./localSnapshot.ts";
import { pageUntouchedSince } from "./pageUntouched.ts";
import { releaseSettings, ROLLBACK_HOLD_KEY, settingsHeld } from "./rollbackHold.ts";
import { withoutOwnWriteTracking } from "./storage.ts";
import { holdsOnlySettings, wholePage } from "./wholePage.ts";

const ANSWER_TIMEOUT_MS = 1_500;
const ISLAND_WAITS_MS = 1_000;
const OTHER_WINDOWS_WAIT_MS = 3_000;
const WINDOWS_WITH_UNSAVED_WORK: readonly string[] = ["screenshot", "pin"];

const OTHER_WINDOW_FINISHES_MS = 300;
const BACKUP_ID = /^pre-update-/;

const native = {
  readState: readUpdateRollbackState,
  sayNotPutBack: sayPageWasNotPutBack,
  letOthersFinish: () => new Promise<void>((resolve) => window.setTimeout(resolve, OTHER_WINDOW_FINISHES_MS)),
};

type Unfinished = NonNullable<UpdateRollbackState["unfinished"]>;

function usedSince(storage: StorageLike, { toVersion, localStorage, outdated, putInPlace }: Unfinished) {
  if (!outdated) return false;
  if (!putInPlace) return true;
  return !pageUntouchedSince(storage, wholePage(putInPlace, localStorage ?? {}), !BACKUP_ID.test(toVersion));
}

export function waitBeforeSettling(windowKind: string | null) {
  if (windowKind === null) return ISLAND_WAITS_MS;
  return WINDOWS_WITH_UNSAVED_WORK.includes(windowKind) ? null : OTHER_WINDOWS_WAIT_MS;
}

export async function settleRollback(storage: StorageLike, { readState, sayNotPutBack, letOthersFinish } = native): Promise<boolean> {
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
  if (unfinished && usedSince(storage, unfinished)) {
    await letOthersFinish();
    if (!held()) return false;
  }
  const kept = unfinished && !usedSince(storage, unfinished) ? unfinished.localStorage : null;
  if (kept) withoutOwnWriteTracking(() => applySnapshot(storage, kept));
  releaseSettings(storage);
  const nothingWasReplaced = unfinished?.putInPlace !== undefined && holdsOnlySettings(unfinished.putInPlace);
  if (unfinished && !kept && !nothingWasReplaced) {
    await sayNotPutBack().catch((error: unknown) => console.error("Failed to say that the page data was left alone", error));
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
