import assert from "node:assert/strict";
import test from "node:test";
import { canTap, followKey, noteShift, placeMoved, TAP_GAP_MS, tapWait } from "../../../src/mobile/src/ui/approvals/approvalGate.ts";

test("a card that slides into the place of the one just approved cannot be tapped until it has been there for the whole gap", () => {
  const guard = followKey(null, "second", 0);
  assert.equal(canTap(guard, "second", 10_000, 9_000, false, 0), true);
  const shiftedAt = 10_000;
  assert.equal(canTap(guard, "second", shiftedAt + TAP_GAP_MS - 1, 0, false, shiftedAt), false);
  assert.equal(tapWait(guard, "second", shiftedAt + 100, 0, shiftedAt), TAP_GAP_MS - 100);
  assert.equal(canTap(guard, "second", shiftedAt + TAP_GAP_MS, 0, false, shiftedAt), true);
});

test("a shift time of zero never holds a card back", () => {
  const guard = followKey(null, "a", 0);
  assert.equal(tapWait(guard, "a", 5_000, 0, 0), 0);
});

test("only a real move of the card counts as a shift", () => {
  assert.equal(placeMoved(null, 120), false);
  assert.equal(placeMoved(120, 120), false);
  assert.equal(placeMoved(120, 120.4), false);
  assert.equal(placeMoved(120, 260), true);
});

test("noteShift keeps the latest time", () => {
  assert.equal(noteShift(500, 400), 500);
  assert.equal(noteShift(500, 900), 900);
});
