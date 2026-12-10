import { test } from "node:test";
import assert from "node:assert/strict";
import { seenOnBar } from "../../../src/desktop/ui/windows/settings/island-layout/mirrorItemState.ts";

const box = (left) => ({ left, top: 0, width: 20, height: 20 });
const frame = (hiding) => ({
  shown: true, miss: null, form: "bar", width: 400, height: 38, html: "<div></div>",
  items: [{ id: "mail", box: box(320) }],
  more: null, middle: { left: 150, top: 0, width: 100, height: 38 }, center: null, hiding,
});
const placed = [
  { id: "status-light", zone: "left" },
  { id: "bar-clock", zone: "center" },
  { id: "mail", zone: "right" },
];

test("an item the idle island does not draw is marked as having nothing to show", () => {
  const seen = seenOnBar(frame(null), placed, new Set());
  assert.equal(seen.get("status-light"), "empty");
  assert.equal(seen.get("bar-clock"), "empty");
  assert.equal(seen.has("mail"), false);
});

test("while a notice or preview covers the bar, no item is marked empty", () => {
  assert.equal(seenOnBar(frame("all"), placed, new Set()).size, 0);
});

test("while summary text pushes the middle items away, only the middle items are spared", () => {
  const seen = seenOnBar(frame("center"), placed, new Set());
  assert.equal(seen.has("bar-clock"), false);
  assert.equal(seen.get("status-light"), "empty");
});
