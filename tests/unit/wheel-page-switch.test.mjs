import assert from "node:assert/strict";
import test from "node:test";
import { IDLE_SWIPE, swipeStep } from "../../src/windows/island/pageSwipe.ts";
import * as wheelPageSwitch from "../../src/windows/island/wheelPageSwitch.ts";
const {
  createWheelPageSwitchTracker,
  normalizeWheelDelta,
  stepPageIndex,
  WHEEL_EXTEND_MS,
  WHEEL_IDLE_RESET_MS,
  WHEEL_LINE_PX,
  WHEEL_SETTLE_MS,
} = wheelPageSwitch;

test("normalizeWheelDelta converts lines and picks the dominant axis", () => {
  assert.equal(normalizeWheelDelta(120, 0, 0), 120);
  assert.equal(normalizeWheelDelta(1, 0, 1), WHEEL_LINE_PX);
  assert.equal(normalizeWheelDelta(5, -60, 0), -60);
});

test("stepPageIndex clamps at both ends without wrapping", () => {
  assert.equal(stepPageIndex(0, -1, 4), 0);
  assert.equal(stepPageIndex(0, 1, 4), 1);
  assert.equal(stepPageIndex(3, 1, 4), 3);
  assert.equal(stepPageIndex(3, -1, 4), 2);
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

test("handleHeaderWheelSwitch steps strictly along visual header pages and stops wheel events from leaking to pageSwipe", () => {
  assert.equal(typeof wheelPageSwitch.handleHeaderWheelSwitch, "function");
  const pages = ["panel:fuyu", "todo", "agents", "battery", "qq", "translation"];
  const tracker = createWheelPageSwitchTracker();
  let currentPage = "agents";
  const visited = [];
  let swipeState = IDLE_SWIPE;
  let leakedSwipes = 0;

  const dispatchWheel = (deltaX, deltaY, now, enabled = true, list = pages) => {
    let prevented = false;
    let stopped = false;
    const switched = wheelPageSwitch.handleHeaderWheelSwitch(
      {
        deltaX,
        deltaY,
        deltaMode: 0,
        preventDefault: () => { prevented = true; },
        stopPropagation: () => { stopped = true; },
      },
      {
        enabled,
        pages: list,
        currentPage,
        tracker,
        now,
        onPageChange: (next) => {
          currentPage = next;
          visited.push(next);
        },
      },
    );
    if (!stopped) {
      const step = swipeStep(swipeState, deltaX, deltaY, now);
      swipeState = step.state;
      if (step.turn !== null) leakedSwipes += 1;
    }
    return { switched, prevented, stopped };
  };

  for (let i = 0; i < 6; i += 1) {
    const result = dispatchWheel(25, 0, 1000 + i * 16);
    assert.equal(result.stopped, true);
  }
  assert.deepEqual(visited, ["battery"]);
  assert.equal(leakedSwipes, 0);

  let now = 2000;
  for (const expected of ["qq", "translation"]) {
    const result = dispatchWheel(0, 60, now);
    assert.equal(result.switched, true);
    assert.equal(result.prevented, true);
    assert.equal(result.stopped, true);
    assert.equal(currentPage, expected);
    now += WHEEL_SETTLE_MS + 50;
  }

  const atEnd = dispatchWheel(60, 0, now);
  assert.equal(atEnd.switched, false);
  assert.equal(atEnd.prevented, false);
  assert.equal(atEnd.stopped, true);
  assert.equal(currentPage, "translation");
  assert.equal(leakedSwipes, 0);

  now += WHEEL_SETTLE_MS + 50;
  const backSequence = ["qq", "battery", "agents", "todo", "panel:fuyu"];
  for (const expected of backSequence) {
    const result = dispatchWheel(0, -60, now);
    assert.equal(result.switched, true);
    assert.equal(currentPage, expected);
    now += WHEEL_SETTLE_MS + 50;
  }

  const atStart = dispatchWheel(-60, 0, now);
  assert.equal(atStart.switched, false);
  assert.equal(atStart.stopped, true);
  assert.equal(currentPage, "panel:fuyu");

  const disabled = dispatchWheel(60, 0, now + 1000, false);
  assert.equal(disabled.switched, false);
  assert.equal(disabled.stopped, false);

  const singlePage = dispatchWheel(60, 0, now + 2000, true, ["todo"]);
  assert.equal(singlePage.switched, false);
  assert.equal(singlePage.stopped, false);
});
