import assert from "node:assert/strict";
import test from "node:test";
import {
  desiredCanvasFrame,
  frameContains,
  parseCanvasFrameState,
  planCanvasFrame,
} from "../../../src/desktop/ui/windows/desktop-widgets/canvasFrame.ts";
import {
  isPointOutsideViewport,
  resolveCrossMonitorDrop,
  resolveResizeStageOffset,
  stagePointFromClient,
} from "../../../src/desktop/ui/windows/desktop-widgets/dragCoords.ts";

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

test("stagePointFromClient keeps drag deltas invariant when canvas frame expands during drag", () => {
  const beforeExpand = stagePointFromClient(50, 40, { left: -400, top: -200 });
  const afterExpand = stagePointFromClient(450, 240, { left: 0, top: 0 });
  assert.deepEqual(beforeExpand, { x: 450, y: 240 });
  assert.deepEqual(afterExpand, { x: 450, y: 240 });
  assert.deepEqual(stagePointFromClient(12, 34, null), { x: 12, y: 34 });
});

test("resolveResizeStageOffset aligns stage from pending frame without window.screenX drift", () => {
  assert.deepEqual(resolveResizeStageOffset({ x: 0, y: 0, width: 1707, height: 1027 }, 1707, 1027, 1), { left: -0, top: -0 });
  assert.deepEqual(resolveResizeStageOffset({ x: 304, y: 204, width: 512, height: 368 }, 513, 367, 1), { left: -304, top: -204 });
  assert.equal(resolveResizeStageOffset({ x: 0, y: 0, width: 1707, height: 1027 }, 512, 368, 1), null);
  assert.equal(resolveResizeStageOffset(null, 1707, 1027, 1), null);
});

test("the stage keeps to whole device pixels after a resize at any display scaling", () => {
  for (const ratio of [1, 1.25, 1.5, 1.75, 2, 2.25]) {
    for (const start of [203, 204, 205, 207, 331]) {
      const offset = resolveResizeStageOffset({ x: start, y: start + 2, width: 512, height: 368 }, 512, 368, ratio);
      for (const value of [offset.left, offset.top]) {
        assert.ok(Math.abs(value * ratio - Math.round(value * ratio)) < 1e-6, `${start} at ${ratio}: ${value}`);
      }
      assert.ok(Math.abs(offset.left + start) <= 0.5 / ratio + 1e-6);
    }
  }
});

test("cross-monitor drop maps physical cursor onto mixed-DPI target monitor preserving grab offset", () => {
  assert.equal(isPointOutsideViewport({ x: 1925, y: 200 }, { width: 1920, height: 1040 }), true);
  assert.equal(isPointOutsideViewport({ x: -12, y: 200 }, { width: 1707, height: 1027 }), true);
  assert.equal(isPointOutsideViewport({ x: 400, y: -8 }, { width: 1707, height: 1027 }), true);
  assert.equal(isPointOutsideViewport({ x: 100, y: 200 }, { width: 1920, height: 1040 }), false);
  const dropped = resolveCrossMonitorDrop(
    { monitorKey: "1920,0:2560x1600", logicalX: 600, logicalY: 300, workWidth: 1707, workHeight: 1027 },
    { x: 120, y: 20 },
    { size: "m" },
  );
  assert.deepEqual(dropped, { monitorKey: "1920,0:2560x1600", x: 480, y: 288 });
  const droppedLeft = resolveCrossMonitorDrop(
    { monitorKey: "-1920,0:1920x1080", logicalX: 1620, logicalY: 220, workWidth: 1920, workHeight: 1040 },
    { x: 100, y: 20 },
    { size: "m" },
  );
  assert.deepEqual(droppedLeft, { monitorKey: "-1920,0:1920x1080", x: 1520, y: 208 });
  const droppedTop = resolveCrossMonitorDrop(
    { monitorKey: "0,-1080:1920x1080", logicalX: 300, logicalY: 980, workWidth: 1920, workHeight: 1040 },
    { x: 40, y: 12 },
    { size: "m" },
  );
  assert.deepEqual(droppedTop, { monitorKey: "0,-1080:1920x1080", x: 256, y: 848 });
});
