import assert from "node:assert/strict";
import test from "node:test";
import { isStopGuarded, RECORDING_STOP_GUARD_MS, remainingStopGuardMs, shouldStartStopGuard } from "../../../src/desktop/ui/features/screenshot/recordingStopGuard.ts";

test("recording stop guard blocks accidental clicks within 350 ms of appearing and releases immediately after", () => {
  assert.equal(RECORDING_STOP_GUARD_MS, 350);
  const shownAt = 10_000;
  assert.equal(isStopGuarded(shownAt, shownAt), true);
  assert.equal(remainingStopGuardMs(shownAt, shownAt), 350);
  assert.equal(isStopGuarded(shownAt, shownAt + 349), true);
  assert.equal(remainingStopGuardMs(shownAt, shownAt + 349), 1);
  assert.equal(isStopGuarded(shownAt, shownAt + 350), false);
  assert.equal(remainingStopGuardMs(shownAt, shownAt + 350), 0);
  assert.equal(isStopGuarded(shownAt, shownAt + 500), false);
});

test("recording stop guard handles null timestamps, clock skew, and active transitions safely", () => {
  assert.equal(isStopGuarded(null, 10_000), false);
  assert.equal(remainingStopGuardMs(null, 10_000), 0);
  assert.equal(isStopGuarded(10_000, 9_950), true);
  assert.equal(remainingStopGuardMs(10_000, 9_950), 350);

  assert.equal(shouldStartStopGuard(false, true), true);
  assert.equal(shouldStartStopGuard(true, true), false);
  assert.equal(shouldStartStopGuard(true, false), false);
  assert.equal(shouldStartStopGuard(false, false), false);
});
