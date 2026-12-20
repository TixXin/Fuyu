import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ACTION_ZONE_HOVER_SELECTOR,
  ACTION_ZONE_PROBE_MS,
  ACTION_ZONE_TARGET_SELECTOR,
  advancePointerTrail,
  classifyHoverIntent,
  EMPTY_POINTER_TRAIL,
  isHeadingTowardActionZone,
  isPointInActionZone,
  resolveHoverExpandDelay,
} from "../../../src/desktop/ui/windows/island/hoverActionZone.ts";

const ACTION_RECTS = [
  { left: 260, top: 8, right: 310, bottom: 30 },
  { left: 318, top: 8, right: 368, bottom: 30 },
];

test("isPointInActionZone covers buttons and tight gaps between adjacent action buttons", () => {
  assert.equal(isPointInActionZone({ x: 280, y: 18 }, ACTION_RECTS), true);
  assert.equal(isPointInActionZone({ x: 314, y: 18 }, ACTION_RECTS), true);
  assert.equal(isPointInActionZone({ x: 252, y: 18 }, ACTION_RECTS), true);
  assert.equal(isPointInActionZone({ x: 120, y: 18 }, ACTION_RECTS), false);
});

test("isHeadingTowardActionZone defers expand while pointer sweeps toward actions and stops once stationary or heading away", () => {
  const now = 1000;
  assert.equal(
    isHeadingTowardActionZone({ x: 110, y: 18, at: 920 }, { x: 150, y: 18, at: 970 }, ACTION_RECTS, now),
    true,
  );
  assert.equal(
    isHeadingTowardActionZone({ x: 150, y: 18, at: 920 }, { x: 110, y: 18, at: 970 }, ACTION_RECTS, now),
    false,
  );
  assert.equal(
    isHeadingTowardActionZone({ x: 110, y: 18, at: 600 }, { x: 150, y: 18, at: 650 }, ACTION_RECTS, now),
    false,
  );
  assert.equal(
    isHeadingTowardActionZone({ x: 120, y: 18, at: 950 }, { x: 120.5, y: 18, at: 980 }, ACTION_RECTS, now),
    false,
  );
});

test("isHeadingTowardActionZone detects downward sweep toward a message banner below the island", () => {
  const banner = [{ left: 40, top: 52, right: 360, bottom: 116 }];
  assert.equal(
    isHeadingTowardActionZone({ x: 160, y: 20, at: 940 }, { x: 160, y: 34, at: 980 }, banner, 1000),
    true,
  );
  assert.equal(
    isHeadingTowardActionZone({ x: 160, y: 34, at: 940 }, { x: 160, y: 18, at: 980 }, banner, 1000),
    false,
  );
});

test("classifyHoverIntent separates action, heading-to-action, and main island zones", () => {
  const now = 2000;
  assert.equal(
    classifyHoverIntent({ overSelector: true, point: { x: 100, y: 18, at: 1990 }, prevPoint: null, actionRects: [], now }),
    "action",
  );
  assert.equal(
    classifyHoverIntent({ overSelector: false, point: { x: 314, y: 18, at: 1990 }, prevPoint: null, actionRects: ACTION_RECTS, now }),
    "action",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: { x: 180, y: 18, at: 1980 },
      prevPoint: { x: 140, y: 18, at: 1940 },
      actionRects: ACTION_RECTS,
      now,
    }),
    "heading-to-action",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: { x: 120, y: 18, at: 1600 },
      prevPoint: { x: 110, y: 18, at: 1550 },
      actionRects: ACTION_RECTS,
      now,
    }),
    "main",
  );
});

test("resolveHoverExpandDelay keeps 0ms feel without action zones and applies a probe window when action zones exist", () => {
  assert.equal(resolveHoverExpandDelay(0, false), 0);
  assert.equal(resolveHoverExpandDelay(300, false), 300);
  assert.equal(resolveHoverExpandDelay(0, true), ACTION_ZONE_PROBE_MS);
  assert.ok(ACTION_ZONE_PROBE_MS >= 150 && ACTION_ZONE_PROBE_MS <= 300);
  assert.equal(resolveHoverExpandDelay(300, true), 300);
  assert.equal(resolveHoverExpandDelay(0, true, 120), ACTION_ZONE_PROBE_MS - 120);
  assert.equal(resolveHoverExpandDelay(0, true, ACTION_ZONE_PROBE_MS + 40), 0);
});

test("classifyHoverIntent probes before expanding when action zones exist and expands immediately when none exist", () => {
  const enteredAt = 1000;
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: null,
      prevPoint: null,
      actionRects: ACTION_RECTS,
      now: enteredAt,
      hoverEnteredAt: enteredAt,
    }),
    "probing",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: { x: 20, y: 18, at: enteredAt + 40 },
      prevPoint: null,
      actionRects: ACTION_RECTS,
      now: enteredAt + 40,
      hoverEnteredAt: enteredAt,
    }),
    "probing",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: null,
      prevPoint: null,
      actionRects: [],
      now: enteredAt,
      hoverEnteredAt: enteredAt,
    }),
    "main",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: { x: 120, y: 18, at: enteredAt + 40 },
      prevPoint: null,
      actionRects: ACTION_RECTS,
      now: enteredAt + ACTION_ZONE_PROBE_MS,
      hoverEnteredAt: enteredAt,
    }),
    "main",
  );
  assert.equal(
    classifyHoverIntent({
      overSelector: false,
      point: { x: 270, y: 35, at: enteredAt + 60 },
      prevPoint: null,
      actionRects: ACTION_RECTS,
      now: enteredAt + ACTION_ZONE_PROBE_MS,
      hoverEnteredAt: enteredAt,
    }),
    "action",
  );
});

test("advancePointerTrail accumulates small high-rate steps toward actions and resets on reversal or pause", () => {
  let trail = EMPTY_POINTER_TRAIL;
  trail = advancePointerTrail(trail, { x: 100, y: 18, at: 1000 });
  assert.deepEqual(trail, { prev: null, curr: { x: 100, y: 18, at: 1000 } });

  trail = advancePointerTrail(trail, { x: 101, y: 18, at: 1008 });
  trail = advancePointerTrail(trail, { x: 102, y: 18, at: 1016 });
  trail = advancePointerTrail(trail, { x: 103, y: 18, at: 1024 });
  assert.equal(trail.prev?.x, 100);
  assert.equal(trail.curr?.x, 103);
  assert.equal(isHeadingTowardActionZone(trail.prev, trail.curr, ACTION_RECTS, 1030), true);

  const duplicate = advancePointerTrail(trail, { x: 103, y: 18, at: 1100 });
  assert.equal(duplicate.curr?.at, 1024);

  const reversed = advancePointerTrail(trail, { x: 101, y: 18, at: 1040 });
  assert.equal(reversed.prev?.x, 103);
  assert.equal(reversed.curr?.x, 101);
  assert.equal(isHeadingTowardActionZone(reversed.prev, reversed.curr, ACTION_RECTS, 1050), false);

  const staleReset = advancePointerTrail(trail, { x: 105, y: 18, at: 1400 });
  assert.deepEqual(staleReset, { prev: null, curr: { x: 105, y: 18, at: 1400 } });
});

test("scrollable collapsed message previews are covered by action zone selectors", () => {
  assert.ok(ACTION_ZONE_TARGET_SELECTOR.includes(".island-message-preview--scroll"));
  assert.ok(ACTION_ZONE_HOVER_SELECTOR.includes(".island-message-preview--scroll:hover"));
});
