import assert from "node:assert/strict";
import test from "node:test";
import {
  handlePosition,
  hexColor,
  hitTest,
  isSelection,
  lockedRect,
  magnifierPosition,
  moveRect,
  pixelAt,
  pixelScale,
  rectFromPoints,
  resizeLocked,
  sizedRect,
  resizeRect,
  toCss,
  toPixels,
} from "../../../src/desktop/ui/features/screenshot/selection.ts";

const BOUNDS = { width: 2560, height: 1440 };

test("the overlay's scale comes from the picture against the view, so 150% and 100% monitors both map to physical pixels", () => {
  const scale = pixelScale(BOUNDS, { width: 2560 / 1.5, height: 1440 / 1.5 });
  assert.equal(scale, 1.5);
  assert.deepEqual(toPixels({ x: 100, y: 200 }, scale), { x: 150, y: 300 });
  assert.deepEqual(toCss({ x: 150, y: 300, width: 30, height: 60 }, scale), { x: 100, y: 200, width: 20, height: 40 });
  assert.equal(pixelScale({ width: 1920, height: 1080 }, { width: 1920, height: 1080 }), 1);
  assert.equal(pixelScale(BOUNDS, { width: 0, height: 0 }), 1);
});

test("a drag in any direction is a rectangle on whole pixels, kept inside the monitor", () => {
  assert.deepEqual(rectFromPoints({ x: 300.4, y: 200.6 }, { x: 100, y: 50 }, BOUNDS), { x: 100, y: 50, width: 200, height: 151 });
  assert.deepEqual(rectFromPoints({ x: -20, y: 10 }, { x: 3000, y: 2000 }, BOUNDS), { x: 0, y: 10, width: 2560, height: 1430 });
  assert.equal(isSelection({ x: 0, y: 0, width: 3, height: 50 }), false);
  assert.equal(isSelection({ x: 0, y: 0, width: 4, height: 4 }), true);
  assert.deepEqual(pixelAt({ x: 2560.2, y: -3 }, BOUNDS), { x: 2559, y: 0 });
});

test("dragging a handle moves its edges, and past the opposite edge it flips", () => {
  const rect = { x: 100, y: 100, width: 200, height: 100 };
  assert.deepEqual(resizeRect(rect, "se", { x: 400, y: 260 }, BOUNDS), { x: 100, y: 100, width: 300, height: 160 });
  assert.deepEqual(resizeRect(rect, "n", { x: 0, y: 40 }, BOUNDS), { x: 100, y: 40, width: 200, height: 160 });
  assert.deepEqual(resizeRect(rect, "e", { x: 50, y: 0 }, BOUNDS), { x: 50, y: 100, width: 50, height: 100 });
});

test("moving keeps the whole selection on the monitor", () => {
  const rect = { x: 100, y: 100, width: 200, height: 100 };
  assert.deepEqual(moveRect(rect, 10, -20, BOUNDS), { x: 110, y: 80, width: 200, height: 100 });
  assert.deepEqual(moveRect(rect, -500, 5000, BOUNDS), { x: 0, y: 1340, width: 200, height: 100 });
});

test("a press grabs a corner, an edge, the inside, or nothing", () => {
  const rect = { x: 100, y: 100, width: 200, height: 100 };
  assert.equal(hitTest(rect, { x: 102, y: 98 }, 6), "nw");
  assert.equal(hitTest(rect, { x: 300, y: 200 }, 6), "se");
  assert.equal(hitTest(rect, { x: 200, y: 104 }, 6), "n");
  assert.equal(hitTest(rect, { x: 297, y: 150 }, 6), "e");
  assert.equal(hitTest(rect, { x: 200, y: 150 }, 6), "inside");
  assert.equal(hitTest(rect, { x: 50, y: 150 }, 6), null);
  assert.deepEqual(handlePosition(rect, "s"), { x: 200, y: 200 });
});

test("colours read as #RRGGBB and the magnifier flips away from the edges", () => {
  assert.equal(hexColor(116, 214, 255), "#74D6FF");
  assert.equal(hexColor(0, 5, 10), "#00050A");
  const box = { width: 132, height: 196 };
  const view = { width: 1000, height: 800 };
  assert.deepEqual(magnifierPosition({ x: 100, y: 100 }, box, view, 20), { x: 120, y: 120 });
  assert.deepEqual(magnifierPosition({ x: 950, y: 750 }, box, view, 20), { x: 798, y: 534 });
});

test("Shift while drawing makes a square in the direction of the drag, cut short at the screen edge", () => {
  const screen = { width: 1000, height: 600 };
  assert.deepEqual(lockedRect({ x: 100, y: 100 }, { x: 300, y: 150 }, 1, screen), { x: 100, y: 100, width: 200, height: 200 });
  assert.deepEqual(lockedRect({ x: 500, y: 300 }, { x: 450, y: 100 }, 1, screen), { x: 300, y: 100, width: 200, height: 200 });
  assert.deepEqual(lockedRect({ x: 900, y: 450 }, { x: 990, y: 590 }, 1, screen), { x: 900, y: 450, width: 100, height: 100 }, "a square never runs off the screen and never turns into a rectangle at the edge");
});

test("Shift on a corner keeps the selection's shape with the opposite corner fixed; on an edge it resizes as before", () => {
  const screen = { width: 1000, height: 600 };
  const wide = { x: 100, y: 100, width: 200, height: 100 };
  assert.deepEqual(resizeLocked(wide, "se", { x: 500, y: 150 }, screen), { x: 100, y: 100, width: 400, height: 200 });
  assert.deepEqual(resizeLocked(wide, "nw", { x: 250, y: 180 }, screen), { x: 250, y: 175, width: 50, height: 25 }, "a drag inward shrinks it and keeps the shape");
  assert.deepEqual(resizeLocked(wide, "e", { x: 500, y: 400 }, screen), { x: 100, y: 100, width: 400, height: 100 });
});

test("a typed size keeps the top-left corner, moves in from the edge if it would not fit, and stays within the screen", () => {
  const screen = { width: 1000, height: 600 };
  assert.deepEqual(sizedRect({ x: 100, y: 100, width: 50, height: 50 }, 1280, 720, screen), { x: 0, y: 0, width: 1000, height: 600 });
  assert.deepEqual(sizedRect({ x: 800, y: 100, width: 50, height: 50 }, 400, 300, screen), { x: 600, y: 100, width: 400, height: 300 });
  assert.deepEqual(sizedRect({ x: 10, y: 10, width: 50, height: 50 }, 1, 1, screen), { x: 10, y: 10, width: 4, height: 4 }, "never smaller than a selection can be");
});
