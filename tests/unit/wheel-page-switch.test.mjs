import assert from "node:assert/strict";
import test from "node:test";
import {
  createWheelPageSwitchTracker,
  normalizeWheelDelta,
  stepPageIndex,
  WHEEL_EXTEND_MS,
  WHEEL_IDLE_RESET_MS,
  WHEEL_LINE_PX,
  WHEEL_SETTLE_MS,
} from "../../src/windows/island/wheelPageSwitch.ts";

test("normalizeWheelDelta converts lines and picks the dominant axis", () => {
  assert.equal(normalizeWheelDelta(120, 0, 0), 120);
  assert.equal(normalizeWheelDelta(1, 0, 1), WHEEL_LINE_PX);
  assert.equal(normalizeWheelDelta(5, -60, 0), -60);
});

test("stepPageIndex wraps around at both ends and preserves single-page index", () => {
  assert.equal(stepPageIndex(0, -1, 4), 3);
  assert.equal(stepPageIndex(0, 1, 4), 1);
  assert.equal(stepPageIndex(3, 1, 4), 0);
  assert.equal(stepPageIndex(3, -1, 4), 2);
  assert.equal(stepPageIndex(0, 1, 1), 0);
  assert.equal(stepPageIndex(0, -1, 1), 0);
});

test("wheel tracker accumulates up to 50px, swallows inertia for 450ms + 150ms extensions, and resets after 200ms idle", () => {
  const tracker = createWheelPageSwitchTracker();
  assert.equal(tracker.feed(20, 1000), 0);
  assert.equal(tracker.feed(20, 1050), 0);
  assert.equal(tracker.feed(15, 1100), 1);
  assert.equal(tracker.feed(80, 1100 + WHEEL_SETTLE_MS - 50), 0);
  assert.equal(tracker.feed(80, 1100 + WHEEL_SETTLE_MS + 50), 0);
  const settled = 1100 + WHEEL_SETTLE_MS + 50 + WHEEL_EXTEND_MS + 10;
  assert.equal(tracker.feed(30, settled), 0);
  assert.equal(tracker.feed(30, settled + WHEEL_IDLE_RESET_MS + 50), 0);
  assert.equal(tracker.feed(-60, settled + WHEEL_IDLE_RESET_MS + 80), -1);
});

test("wheel tracker uses shorter cooldown without 150ms extension for discrete mouse wheel notches", () => {
  const tracker = createWheelPageSwitchTracker();
  assert.equal(tracker.feed(100, 1000), 1);
  assert.equal(tracker.feed(100, 1120), 0);
  assert.equal(tracker.feed(100, 1210), 1);
  assert.equal(tracker.feed(120, 1420), 1);
  assert.equal(tracker.feed(normalizeWheelDelta(2, 0, 1), 2000, 1), 1);
  assert.equal(tracker.feed(normalizeWheelDelta(2, 0, 1), 2210, 1), 1);
});

test("wheel tracker unlocks immediately on reverse scroll during cooldown", () => {
  const tracker = createWheelPageSwitchTracker();
  assert.equal(tracker.feed(120, 1000), 1);
  assert.equal(tracker.feed(-120, 1080), -1);
  assert.equal(tracker.feed(100, 1150), 1);

  assert.equal(tracker.feed(25, 2000), 0);
  assert.equal(tracker.feed(30, 2030), 1);
  assert.equal(tracker.feed(-25, 2120), 0);
  assert.equal(tracker.feed(-30, 2150), -1);
});

test("wheel tracker uses shorter cooldown for scaled Windows WebView2 mouse wheel notches across 110%–200% DPI", () => {
  const scale125 = createWheelPageSwitchTracker();
  assert.equal(scale125.feed(80, 1000, 0, 1.25), 1);
  assert.equal(scale125.feed(80, 1120, 0, 1.25), 0);
  assert.equal(scale125.feed(80, 1210, 0, 1.25), 1);
  assert.equal(scale125.feed(96, 1420, 0, 1.25), 1);

  const scale150 = createWheelPageSwitchTracker();
  const notch150 = Math.fround(100 / 1.5);
  assert.equal(scale150.feed(notch150, 1000, 0, 1.5), 1);
  assert.equal(scale150.feed(notch150, 1120, 0, 1.5), 0);
  assert.equal(scale150.feed(notch150, 1210, 0, 1.5), 1);
  assert.equal(scale150.feed(160 / 1.5, 1420, 0, 1.5), 1);

  const scale175 = createWheelPageSwitchTracker();
  const notch175 = 100 / 1.75;
  assert.equal(scale175.feed(notch175, 1000, 0, 1.75), 1);
  assert.equal(scale175.feed(notch175, 1210, 0, 1.75), 1);
  assert.equal(scale175.feed(120 / 1.75, 1420, 0, 1.75), 1);

  const scale200 = createWheelPageSwitchTracker();
  assert.equal(scale200.feed(50, 1000, 0, 2), 1);
  assert.equal(scale200.feed(50, 1210, 0, 2), 1);
  assert.equal(scale200.feed(60, 1420, 0, 2), 1);

  const floatJitter = createWheelPageSwitchTracker();
  const notch110 = Math.fround(100 * 1.1) / Math.fround(1.1);
  const notch4Lines = Math.fround(4 * (100 / 3));
  assert.equal(floatJitter.feed(notch110, 1000, 0, 1.1), 1);
  assert.equal(floatJitter.feed(notch110, 1210, 0, 1.1), 1);
  assert.equal(floatJitter.feed(notch4Lines, 1420, 0, 1.25), 1);
});

test("wheel tracker keeps 450ms inertia lock for fractional or multi-frame trackpad bursts", () => {
  const fractional = createWheelPageSwitchTracker();
  assert.equal(fractional.feed(110.5, 1000), 1);
  assert.equal(fractional.feed(110.5, 1250), 0);

  const retinaTrackpad = createWheelPageSwitchTracker();
  assert.equal(retinaTrackpad.feed(110.5, 1000, 0, 2), 1);
  assert.equal(retinaTrackpad.feed(110.5, 1250, 0, 2), 0);

  const scaledTrackpad = createWheelPageSwitchTracker();
  assert.equal(scaledTrackpad.feed(166 / 1.5, 1000, 0, 1.5), 1);
  assert.equal(scaledTrackpad.feed(73.2, 1250, 0, 1.5), 0);

  const burst = createWheelPageSwitchTracker();
  assert.equal(burst.feed(110, 2000), 1);
  assert.equal(burst.feed(40, 2020), 0);
  assert.equal(burst.feed(60, 2250), 0);
});

test("wheel tracker falls back to 450ms lock with 150ms extensions on rapid 16ms integer 120px trackpad stream", () => {
  const stream = createWheelPageSwitchTracker();
  const steps = [];
  for (let frame = 0; frame < 40; frame += 1) {
    steps.push(stream.feed(120, frame * 16));
  }
  assert.deepEqual(steps.filter((step) => step !== 0), [1]);

  const flick = createWheelPageSwitchTracker();
  assert.equal(flick.feed(120, 1000), 1);
  assert.equal(flick.feed(120, 1016), 0);
  assert.equal(flick.feed(120, 1250), 0);
  assert.equal(flick.feed(120, 1440), 0);
  assert.equal(flick.feed(120, 1550), 0);

  const scaledStream = createWheelPageSwitchTracker();
  const scaledSteps = [];
  for (let frame = 0; frame < 40; frame += 1) {
    scaledSteps.push(scaledStream.feed(100 / 1.5, frame * 16, 0, 1.5));
  }
  assert.deepEqual(scaledSteps.filter((step) => step !== 0), [1]);
});
