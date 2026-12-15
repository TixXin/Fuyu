import assert from "node:assert/strict";
import test from "node:test";
import { computeRowMenuPosition } from "../../../src/desktop/ui/components/list/rowMenuPlace.ts";

const SURFACE = { top: 18, bottom: 260, left: 10, right: 550 };

test("places a short menu directly below the anchor when space below is enough", () => {
  const pos = computeRowMenuPosition({
    anchor: { top: 52, bottom: 76, left: 480, right: 530 },
    area: SURFACE,
    contentHeight: 120,
    preferredWidth: 200,
    align: "end",
  });
  assert.equal(pos.top, 80);
  assert.equal(pos.left, 330);
  assert.equal(pos.width, 200);
  assert.equal(pos.maxHeight, 242);
});

test("flips a short menu above the anchor when space below is tight", () => {
  const pos = computeRowMenuPosition({
    anchor: { top: 210, bottom: 234, left: 480, right: 530 },
    area: SURFACE,
    contentHeight: 120,
    preferredWidth: 200,
    align: "end",
  });
  assert.equal(pos.top, 86);
  assert.ok(pos.top + 120 <= 210);
});

test("constrains a tall language list below a top anchor without covering it or exceeding the island", () => {
  const pos = computeRowMenuPosition({
    anchor: { top: 52, bottom: 76, left: 24, right: 118 },
    area: SURFACE,
    contentHeight: 445,
    preferredWidth: 184,
    align: "start",
  });
  assert.equal(pos.left, 24);
  assert.equal(pos.top, 80);
  assert.equal(pos.maxHeight, 180);
  assert.ok(pos.top + pos.maxHeight <= SURFACE.bottom);
});

test("flips a tall list upward with bounded maxHeight when more space is above the anchor", () => {
  const pos = computeRowMenuPosition({
    anchor: { top: 224, bottom: 248, left: 24, right: 118 },
    area: SURFACE,
    contentHeight: 445,
    preferredWidth: 184,
    align: "start",
  });
  assert.equal(pos.top, SURFACE.top);
  assert.equal(pos.maxHeight, 202);
  assert.ok(pos.top + pos.maxHeight <= 220);
});

test("clamps start-aligned menus inside narrow areas without overflowing the right edge", () => {
  const narrow = { top: 18, bottom: 210, left: 8, right: 312 };
  const pos = computeRowMenuPosition({
    anchor: { top: 44, bottom: 68, left: 190, right: 290 },
    area: narrow,
    contentHeight: 445,
    preferredWidth: 184,
    align: "start",
  });
  assert.equal(pos.left, 128);
  assert.equal(pos.left + pos.width, 312);
  assert.ok(pos.left >= narrow.left);
});

test("falls back to full area height when neither side has enough room in a very short panel", () => {
  const tiny = { top: 10, bottom: 160, left: 8, right: 312 };
  const pos = computeRowMenuPosition({
    anchor: { top: 72, bottom: 96, left: 24, right: 100 },
    area: tiny,
    contentHeight: 445,
    preferredWidth: 184,
    align: "start",
  });
  assert.equal(pos.top, tiny.top);
  assert.equal(pos.maxHeight, 150);
});
