import assert from "node:assert/strict";
import test from "node:test";
import {
  arrangeDesktopRect,
  desktopArrangeGuides,
  desktopRectsCollide,
  resolveDesktopLayout,
} from "../../../src/desktop/ui/features/desktop-widgets/arrange.ts";
import {
  addDesktopWidgetInstance,
  cycleDesktopWidgetSize,
  desktopWidgetDimensions,
} from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";

const CANVAS = { width: 1280, height: 800 };

function rectOf(item) {
  return { x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) };
}

function assertNoOverlap(rects, label) {
  for (let i = 0; i < rects.length; i += 1) {
    for (let j = i + 1; j < rects.length; j += 1) {
      assert.equal(desktopRectsCollide(rects[i], rects[j]), false, `${label}: ${i} overlaps ${j}`);
    }
  }
}

test("a drop on free space lands on the 16px grid without being moved", () => {
  const result = arrangeDesktopRect({ x: 101, y: 69, width: 208, height: 144 }, [], CANVAS);
  assert.deepEqual(result.rect, { x: 96, y: 64, width: 208, height: 144 });
  assert.equal(result.moved, false);
  assert.equal(result.rejected, false);
});

test("a drop that would overlap another card lands on the nearest free spot with the card gap", () => {
  const other = { x: 400, y: 100, width: 320, height: 176 };
  const result = arrangeDesktopRect({ x: 420, y: 120, width: 208, height: 144 }, [other], CANVAS);
  assert.equal(result.moved, true);
  assert.equal(result.rejected, false);
  assert.equal(desktopRectsCollide(result.rect, other, 16), false);
  assert.deepEqual(result.rect, { x: 416, y: 304, width: 208, height: 144 });
});

test("when no free spot exists the card goes back to where it started", () => {
  const canvas = { width: 400, height: 260 };
  const other = { x: 16, y: 16, width: 368, height: 228 };
  const origin = { x: 16, y: 16, width: 128, height: 96 };
  const result = arrangeDesktopRect({ x: 40, y: 40, width: 128, height: 96 }, [other], canvas, { origin });
  assert.equal(result.rejected, true);
  assert.deepEqual(result.rect, origin);
  assert.deepEqual(result.guides, []);
});

test("cards within 8px of a neighbour edge snap to it, keep the gap and show a guide", () => {
  const other = { x: 403, y: 100, width: 320, height: 176 };
  const result = arrangeDesktopRect({ x: 744, y: 104, width: 208, height: 144 }, [other], CANVAS);
  assert.equal(result.rect.x, 403 + 320 + 16);
  assert.equal(result.rect.y, 100);
  assert.ok(result.guides.some((g) => g.axis === "x" && g.kind === "gap" && g.at === 403 + 320 + 8));
  assert.ok(result.guides.some((g) => g.axis === "y" && g.kind === "edge" && g.at === 100));
});

test("guides mark centre alignment and canvas edges", () => {
  const other = { x: 400, y: 400, width: 320, height: 176 };
  const centred = desktopArrangeGuides({ x: 456, y: 96, width: 208, height: 144 }, [other], CANVAS);
  assert.ok(centred.some((g) => g.axis === "x" && g.kind === "center" && g.at === 560));
  const atEdge = desktopArrangeGuides({ x: 16, y: 16, width: 208, height: 144 }, [], CANVAS);
  assert.ok(atEdge.some((g) => g.axis === "x" && g.kind === "canvas" && g.at === 16));
  assert.ok(atEdge.some((g) => g.axis === "y" && g.kind === "canvas" && g.at === 16));
  assert.deepEqual(desktopArrangeGuides({ x: 300, y: 300, width: 208, height: 144 }, [], CANVAS), []);
});

test("resolveDesktopLayout moves only cards that really overlap and keeps touching legacy cards", () => {
  const layout = resolveDesktopLayout(
    [
      { id: "a", rect: { x: 32, y: 32, width: 320, height: 176 } },
      { id: "touching", rect: { x: 352, y: 32, width: 208, height: 144 } },
      { id: "fallen-back", rect: { x: 48, y: 48, width: 320, height: 176 } },
    ],
    CANVAS,
  );
  assert.deepEqual(layout.get("a"), { x: 32, y: 32, width: 320, height: 176 });
  assert.deepEqual(layout.get("touching"), { x: 352, y: 32, width: 208, height: 144 });
  assertNoOverlap([...layout.values()], "resolved layout");
  assert.notDeepEqual(layout.get("fallen-back"), { x: 48, y: 48, width: 320, height: 176 });
});

test("adding a card never stacks it on a card in another column", () => {
  const settings = {
    enabled: true,
    monitorKey: null,
    locked: false,
    opacity: 84,
    widgets: [{ id: "wide", widgetId: "todos", size: "m", x: 608, y: 32, width: 480, height: 304 }],
  };
  const next = addDesktopWidgetInstance(settings, "weather", "m", CANVAS.width, CANVAS.height);
  assertNoOverlap(next.widgets.map(rectOf), "after add");
});

test("cycling to a bigger size pushes the card off its neighbour or keeps the old size", () => {
  const base = {
    enabled: true,
    monitorKey: null,
    locked: false,
    opacity: 84,
    widgets: [
      { id: "todos", size: "m", x: 32, y: 32 },
      { id: "system-status", size: "s", x: 32, y: 224 },
    ],
  };
  const grown = cycleDesktopWidgetSize(base, "todos", ["m", "l"], CANVAS.width, CANVAS.height);
  assert.equal(grown.widgets[0].size, "l");
  assertNoOverlap(grown.widgets.map(rectOf), "after cycle");

  const cramped = cycleDesktopWidgetSize(base, "todos", ["m", "l"], 360, 420);
  assert.deepEqual(cramped.widgets[0], base.widgets[0]);
});
