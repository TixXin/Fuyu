import assert from "node:assert/strict";
import test from "node:test";
import {
  clampSeekMs,
  KEY_SEEK_STEP_MS,
  seekMsFromKey,
  seekMsFromRatio,
  seekMsFromWheel,
  WHEEL_SEEK_STEP_MS,
  wheelSeekDeltaMs,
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

test("seekMsFromWheel moves 5 s per 100 px: forward on wheel up or right, backward on wheel down or left, clamped to the track", () => {
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: -100, deltaX: 0 }), 30_000 + WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: 100, deltaX: 0 }), 30_000 - WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: 0, deltaX: 100 }), 30_000 + WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: 0, deltaX: -100 }), 30_000 - WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(2_000, 180_000, { deltaY: 100, deltaX: 0 }), 0);
  assert.equal(seekMsFromWheel(178_000, 180_000, { deltaY: -100, deltaX: 0 }), 180_000);
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: 0, deltaX: 0 }), null);
  assert.equal(seekMsFromWheel(30_000, 0, { deltaY: -100, deltaX: 0 }), null);
});

test("reversing the wheel swaps the seek direction", () => {
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: -100, deltaX: 0 }, true), 30_000 - WHEEL_SEEK_STEP_MS);
  assert.equal(seekMsFromWheel(30_000, 180_000, { deltaY: 100, deltaX: 0 }, true), 30_000 + WHEEL_SEEK_STEP_MS);
  assert.equal(wheelSeekDeltaMs({ deltaY: 0, deltaX: 100 }, true), -WHEEL_SEEK_STEP_MS);
});

test("a mouse notch is a full step however few pixels the system reports, a trackpad moves by distance", () => {
  assert.equal(wheelSeekDeltaMs({ deltaY: -4, deltaX: 0, wheelDeltaY: 120 }), WHEEL_SEEK_STEP_MS);
  assert.equal(wheelSeekDeltaMs({ deltaY: -8, deltaX: 0, wheelDeltaY: 240 }), 2 * WHEEL_SEEK_STEP_MS);
  assert.equal(wheelSeekDeltaMs({ deltaY: -6, deltaX: 0, wheelDeltaY: 18 }), 300);
  assert.equal(wheelSeekDeltaMs({ deltaY: 2, deltaX: 0 }), -100);
  assert.equal(wheelSeekDeltaMs({ deltaY: -3, deltaX: 0, deltaMode: 1 }), 3 * 40 * 50);
  assert.equal(wheelSeekDeltaMs({ deltaY: -5_000, deltaX: 0 }), 3 * WHEEL_SEEK_STEP_MS);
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
