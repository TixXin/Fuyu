import assert from "node:assert/strict";
import test from "node:test";
import { createOverlayDismissTracker, hasOpenOverlay } from "../../src/windows/island/blankClick.ts";
import { OPEN_OVERLAY_TARGET } from "../../src/windows/island/pageArrows.ts";

test("hasOpenOverlay queries OPEN_OVERLAY_TARGET on the given root", () => {
  const queries = [];
  const root = {
    querySelector(selector) {
      queries.push(selector);
      return null;
    },
  };
  assert.equal(hasOpenOverlay(root), false);
  assert.deepEqual(queries, [OPEN_OVERLAY_TARGET]);
  assert.equal(hasOpenOverlay({ querySelector: () => ({ tagName: "DIV" }) }), true);
});

test("clicking blank space while an overlay is open dismisses only the overlay, and the next click collapses", () => {
  const tracker = createOverlayDismissTracker();

  tracker.pointerDown(0, true);
  assert.equal(tracker.click(1), true);
  assert.equal(tracker.dismissedOverlay(), true);

  tracker.pointerDown(0, false);
  assert.equal(tracker.click(1), false);
  assert.equal(tracker.dismissedOverlay(), false);
});

test("keyboard or programmatic click without a pointer press never blocks collapse even after an uncompleted press", () => {
  const tracker = createOverlayDismissTracker();

  tracker.pointerDown(0, true);
  assert.equal(tracker.click(0), false);
  assert.equal(tracker.dismissedOverlay(), false);

  tracker.pointerDown(0, true);
  tracker.reset();
  assert.equal(tracker.click(1), false);
  assert.equal(tracker.dismissedOverlay(), false);
});

test("non-primary pointer presses do not arm the overlay dismiss guard", () => {
  const tracker = createOverlayDismissTracker();
  tracker.pointerDown(2, true);
  assert.equal(tracker.click(1), false);
  assert.equal(tracker.dismissedOverlay(), false);
});
