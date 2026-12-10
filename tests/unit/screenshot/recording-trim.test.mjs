import assert from "node:assert/strict";
import test from "node:test";
import {
  formatTrimTime,
  isFullTrimRange,
  isGifPath,
  MIN_TRIM_SECONDS,
  normalizeTrimRange,
} from "../../../src/desktop/ui/features/screenshot/recordingTrim.ts";

test("normalizeTrimRange clamps bounds and enforces minimum clip span", () => {
  assert.deepEqual(normalizeTrimRange(-2, 20, 10), { startSec: 0, endSec: 10 });
  assert.deepEqual(normalizeTrimRange(5, 5, 10), { startSec: 5, endSec: 5 + MIN_TRIM_SECONDS });
  assert.deepEqual(normalizeTrimRange(9.95, 10, 10), { startSec: 9.8, endSec: 10 });
  assert.deepEqual(normalizeTrimRange(1.25, 4.75, 10), { startSec: 1.25, endSec: 4.75 });
  assert.deepEqual(normalizeTrimRange(0, 0.1, 0.1), { startSec: 0, endSec: 0.1 });
  assert.deepEqual(normalizeTrimRange(0, 5, 0), { startSec: 0, endSec: 0 });
});

test("isFullTrimRange identifies full clips vs head/tail trims", () => {
  assert.equal(isFullTrimRange(0, 12, 12), true);
  assert.equal(isFullTrimRange(0.02, 11.98, 12), true);
  assert.equal(isFullTrimRange(0.5, 12, 12), false);
  assert.equal(isFullTrimRange(0, 10.5, 12), false);
});

test("formatTrimTime and isGifPath handle edge inputs cleanly", () => {
  assert.equal(formatTrimTime(0), "00:00.0");
  assert.equal(formatTrimTime(-5), "00:00.0");
  assert.equal(formatTrimTime(65.46), "01:05.5");
  assert.equal(isGifPath("C:\\Videos\\Fuyu_1.GIF"), true);
  assert.equal(isGifPath("/tmp/clip.mp4"), false);
});
