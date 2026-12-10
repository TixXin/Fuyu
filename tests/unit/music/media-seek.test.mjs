import assert from "node:assert/strict";
import test from "node:test";
import {
  clampSeekMs,
  KEY_SEEK_STEP_MS,
  seekMsFromKey,
  seekMsFromRatio,
  seekMsFromWheel,
  WHEEL_SEEK_STEP_MS,
} from "../../../src/desktop/ui/features/media/seek.ts";

test("clampSeekMs and seekMsFromRatio clamp to track bounds", () => {
  assert.equal(clampSeekMs(-500, 180_000), 0);
  assert.equal(clampSeekMs(250_000, 180_000), 180_000);
  assert.equal(clampSeekMs(42_499.6, 180_000), 42_500);
  assert.equal(clampSeekMs(10_000, 0), 0);
  assert.equal(seekMsFromRatio(0.5, 200_000), 100_000);
  assert.equal(seekMsFromRatio(-0.2, 200_000), 0);
  assert.equal(seekMsFromRatio(1.4, 200_000), 200_000);
});

test("seekMsFromWheel steps forward on wheel up or horizontal right and backward on wheel down or left", () => {
  assert.equal(seekMsFromWheel(30_000, 180_000, -100, 0), 30_000 + WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, 100, 0), 30_000 - WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, 0, 50), 30_000 + WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, 0, -50), 30_000 - WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(2_000, 180_000, 100, 0), 0);
  assert.equal(seekMsFromWheel(178_000, 180_000, -100, 0), 180_000);
  assert.equal(seekMsFromWheel(30_000, 180_000, 0, 0), null);
  assert.equal(seekMsFromWheel(30_000, 0, -100, 0), null);
});

test("seekMsFromKey handles arrow keys, Home, and End", () => {
  assert.equal(seekMsFromKey(30_000, 180_000, "ArrowRight"), 30_000 + KEY_SEEK_STEP_MS);
  assert.equal(seekMsFromKey(30_000, 180_000, "ArrowUp"), 30_000 + KEY_SEEK_STEP_MS);
  assert.equal(seekMsFromKey(30_000, 180_000, "ArrowLeft"), 30_000 - KEY_SEEK_STEP_MS);
  assert.equal(seekMsFromKey(30_000, 180_000, "ArrowDown"), 30_000 - KEY_SEEK_STEP_MS);
  assert.equal(seekMsFromKey(30_000, 180_000, "Home"), 0);
  assert.equal(seekMsFromKey(30_000, 180_000, "End"), 180_000);
  assert.equal(seekMsFromKey(30_000, 180_000, "Enter"), null);
});
