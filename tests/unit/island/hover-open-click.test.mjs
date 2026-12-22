import assert from "node:assert/strict";
import test from "node:test";
import {
  createHoverOpenPress,
  forgetHoverOpen,
  HOVER_OPEN_CLICK_GRACE_MS,
  noteHoverOpen,
  pressConfirmsHoverOpen,
  takeHoverOpenConfirmation,
} from "../../../src/desktop/ui/windows/island/hoverOpenClick.ts";

test("a press right after hover opened the island confirms the open instead of collapsing it", () => {
  assert.equal(pressConfirmsHoverOpen(1_000, 1_150), true);
  assert.equal(pressConfirmsHoverOpen(1_000, 1_000), true);
  assert.equal(pressConfirmsHoverOpen(1_000, 1_000 + HOVER_OPEN_CLICK_GRACE_MS), true);
});

test("a press later than the grace, before the hover open, or without any hover open collapses as usual", () => {
  assert.equal(pressConfirmsHoverOpen(1_000, 1_001 + HOVER_OPEN_CLICK_GRACE_MS), false);
  assert.equal(pressConfirmsHoverOpen(1_000, 999), false);
  assert.equal(pressConfirmsHoverOpen(null, 1_150), false);
  assert.equal(pressConfirmsHoverOpen(1_000, null), false);
});

test("only the first blank click after a hover open is kept from collapsing", () => {
  noteHoverOpen(5_000);
  assert.equal(takeHoverOpenConfirmation(5_150), true);
  assert.equal(takeHoverOpenConfirmation(5_200), false);
});

test("a late click spends the hover open so a quick second click still collapses", () => {
  noteHoverOpen(5_000);
  assert.equal(takeHoverOpenConfirmation(5_000 + HOVER_OPEN_CLICK_GRACE_MS + 1), false);
  assert.equal(takeHoverOpenConfirmation(5_000 + 10), false);
});

test("collapsing the island forgets the hover open", () => {
  noteHoverOpen(8_000);
  forgetHoverOpen();
  assert.equal(takeHoverOpenConfirmation(8_100), false);
});

test("a press on a button right after the hover open spends it, so a blank click that follows collapses", () => {
  const press = createHoverOpenPress();
  noteHoverOpen(9_000);
  press.pressed(9_100);
  press.pressed(9_300);
  assert.equal(press.blankClickConfirmsOpen(), false);

  noteHoverOpen(10_000);
  press.pressed(10_100);
  assert.equal(press.blankClickConfirmsOpen(), true, "the first press, landing on blank, still confirms the open");
  assert.equal(press.blankClickConfirmsOpen(), false);
});

test("a right-click spends nothing and a reset drops a pending confirmation", () => {
  const press = createHoverOpenPress();
  noteHoverOpen(11_000);
  press.pressed(null);
  press.pressed(11_100);
  press.reset();
  assert.equal(press.blankClickConfirmsOpen(), false);
});
