import assert from "node:assert/strict";
import test from "node:test";
import {
  desiredCanvasFrame,
  frameContains,
  parseCanvasFrameState,
  planCanvasFrame,
} from "../../../src/desktop/ui/features/desktop-widgets/frame.ts";

const work = { width: 1920, height: 1040 };
const card = { x: 400, y: 300, width: 320, height: 176 };

test("desired frame wraps every card with padding and stays inside the work area", () => {
  const frame = desiredCanvasFrame([card, { x: 1800, y: 900, width: 100, height: 100 }], work);
  assert.deepEqual(frame, { x: 304, y: 204, width: 1616, height: 836 });
});

test("an empty canvas shrinks to the minimum frame", () => {
  assert.deepEqual(desiredCanvasFrame([], work), { x: 0, y: 0, width: 64, height: 64 });
});

test("a card near the corner is padded only inward", () => {
  const frame = desiredCanvasFrame([{ x: 16, y: 16, width: 200, height: 100 }], work);
  assert.deepEqual(frame, { x: 0, y: 0, width: 312, height: 212 });
});

test("growing applies at once and shrinking is deferred", () => {
  const small = desiredCanvasFrame([card], work);
  const moved = { ...card, x: 1200 };
  const grow = planCanvasFrame(small, work, [moved], false);
  assert.ok(grow.now && frameContains(grow.now, small) && frameContains(grow.now, desiredCanvasFrame([moved], work)));
  assert.deepEqual(grow.later, desiredCanvasFrame([moved], work));
  const shrink = planCanvasFrame({ x: 0, y: 0, width: 1920, height: 1040 }, work, [card], false);
  assert.equal(shrink.now, null);
  assert.deepEqual(shrink.later, small);
  assert.deepEqual(planCanvasFrame(small, work, [card], false), { now: null, later: null });
});

test("expanded mode jumps to the full work area and never shrinks back on its own", () => {
  const small = desiredCanvasFrame([card], work);
  assert.deepEqual(planCanvasFrame(small, work, [card], true), { now: { x: 0, y: 0, width: 1920, height: 1040 }, later: null });
  assert.deepEqual(planCanvasFrame({ x: 0, y: 0, width: 1920, height: 1040 }, work, [card], true), { now: null, later: null });
});

test("frame payloads from the host are validated", () => {
  assert.equal(parseCanvasFrameState(null), null);
  assert.equal(parseCanvasFrameState({ x: 0, y: 0, width: 0, height: 10, workWidth: 10, workHeight: 10 }), null);
  assert.deepEqual(
    parseCanvasFrameState({ x: 1, y: 2, width: 3, height: 4, workWidth: 5, workHeight: 6 }),
    { x: 1, y: 2, width: 3, height: 4, workWidth: 5, workHeight: 6 },
  );
});
