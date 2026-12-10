import assert from "node:assert/strict";
import test from "node:test";
import { createIslandBackStack } from "../../../src/desktop/ui/lib/island-back/backStack.ts";
import { createOverlayDismissTracker, hasOpenOverlay, runBlankClick } from "../../../src/desktop/ui/windows/island/blankClick.ts";
import { OPEN_OVERLAY_TARGET } from "../../../src/desktop/ui/windows/island/pageArrows.ts";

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

test("runBlankClick prioritizes open overlays, then registered subview back handlers, then panel collapse", () => {
  const tracker = createOverlayDismissTracker();
  const stack = createIslandBackStack();
  const events = [];
  let inSubview = true;
  const unregister = stack.register(() => {
    if (!inSubview) return false;
    inSubview = false;
    events.push("back");
  });

  tracker.pointerDown(0, true);
  tracker.click(1);
  assert.equal(runBlankClick(tracker.dismissedOverlay(), stack.stepBack, () => events.push("collapse")), "dismissed-overlay");
  assert.deepEqual(events, []);
  assert.equal(inSubview, true);

  tracker.pointerDown(0, false);
  tracker.click(1);
  assert.equal(runBlankClick(tracker.dismissedOverlay(), stack.stepBack, () => events.push("collapse")), "stepped-back");
  assert.deepEqual(events, ["back"]);
  assert.equal(inSubview, false);

  tracker.pointerDown(0, false);
  tracker.click(1);
  assert.equal(runBlankClick(tracker.dismissedOverlay(), stack.stepBack, () => events.push("collapse")), "collapsed");
  assert.deepEqual(events, ["back", "collapse"]);

  unregister();
});

test("createIslandBackStack unwinds deeper subviews before outer containers regardless of registration order", () => {
  const stack = createIslandBackStack();
  const calls = [];
  let mailOpen = true;
  let detailsOpen = true;

  const stopInner = stack.register(() => {
    if (!mailOpen) return false;
    mailOpen = false;
    calls.push("mail");
  }, 1);
  const stopOuter = stack.register(() => {
    if (!detailsOpen) return false;
    detailsOpen = false;
    calls.push("details");
  }, 0);

  assert.equal(stack.stepBack(), true);
  assert.deepEqual(calls, ["mail"]);

  assert.equal(stack.stepBack(), true);
  assert.deepEqual(calls, ["mail", "details"]);

  assert.equal(stack.stepBack(), false);

  stopInner();
  stopOuter();
});

test("createIslandBackStack skips inactive handlers returning false and ignores removed handlers", () => {
  const stack = createIslandBackStack();
  const calls = [];
  const stopOuter = stack.register(() => {
    calls.push("outer");
  }, 0);
  const stopRemoved = stack.register(() => {
    calls.push("removed");
  }, 1);
  const stopWideLayout = stack.register(() => false, 2);

  stopRemoved();
  stopRemoved();
  assert.equal(stack.stepBack(), true);
  assert.deepEqual(calls, ["outer"]);

  stopOuter();
  assert.equal(stack.stepBack(), false);
  stopWideLayout();
});
