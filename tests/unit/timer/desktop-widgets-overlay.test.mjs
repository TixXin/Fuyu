import assert from "node:assert/strict";
import test from "node:test";
import {
  combineHitRects,
  measureOverlayHits,
  sameHitRects,
} from "../../../src/desktop/ui/windows/desktop-widgets/overlayHitRects.ts";

const VIEW = { width: 1280, height: 800 };

function node(box, classes = [], { attrs = {}, children = [] } = {}) {
  const matchesOne = (part) => {
    const trimmed = part.trim();
    if (trimmed.startsWith(".")) return classes.includes(trimmed.slice(1));
    const attr = /^\[([\w-]+)(?:='([^']*)')?\]$/.exec(trimmed);
    if (!attr) return false;
    if (!(attr[1] in attrs)) return false;
    return attr[2] === undefined || attrs[attr[1]] === attr[2];
  };
  return {
    classes,
    attrs,
    children,
    getBoundingClientRect: () => ({ left: box[0], top: box[1], width: box[2], height: box[3] }),
    matches: (selector) => selector.split(",").some(matchesOne),
  };
}

function scope(nodes) {
  const all = [];
  const walk = (list) => list.forEach((item) => { all.push(item); walk(item.children); });
  walk(nodes);
  return { querySelectorAll: (selector) => all.filter((item) => item.matches(selector)) };
}

const floatPortal = (layer) => node([0, 0, 0, 0], ["plugin-slot", "fuyu-ui-portal", "fuyu-ui-portal--float"], { children: [layer] });

test("an open fuyu-plugin/ui menu makes the whole canvas take clicks so a click outside reaches it", () => {
  const menu = node([600, 300, 180, 120], ["fuyu-ui-layer", "fuyu-ui-menu"]);
  const hits = measureOverlayHits(scope([floatPortal(menu)]), VIEW);
  assert.equal(hits.capture, true);
  assert.deepEqual(combineHitRects([{ x: 500, y: 260, width: 120, height: 80 }], hits, VIEW), [
    { x: 0, y: 0, width: 1280, height: 800 },
  ]);
});

test("a plugin's own portal content adds its box beside the cards without blocking the rest of the desktop", () => {
  const drawn = node([620, 300, 160, 90], ["my-menu"]);
  const hits = measureOverlayHits(scope([floatPortal(drawn)]), VIEW);
  assert.equal(hits.capture, false);
  assert.deepEqual(combineHitRects([{ x: 500, y: 260, width: 120, height: 80 }], hits, VIEW), [
    { x: 500, y: 260, width: 120, height: 80 },
    { x: 620, y: 300, width: 160, height: 90 },
  ]);
});

test("data-fuyu-hit-overlay adds the element and its value capture also takes the whole canvas", () => {
  const plain = node([40, 40, 100, 50], [], { attrs: { "data-fuyu-hit-overlay": "" } });
  assert.deepEqual(measureOverlayHits(scope([plain]), VIEW), {
    rects: [{ x: 40, y: 40, width: 100, height: 50 }],
    capture: false,
  });
  const capturing = node([40, 40, 100, 50], [], { attrs: { "data-fuyu-hit-overlay": "capture" } });
  assert.equal(measureOverlayHits(scope([capturing]), VIEW).capture, true);
});

test("hidden or off-screen overlays never punch a hole into the desktop, and edge overlays are cut to the canvas", () => {
  const hidden = node([0, 0, 0, 0], [], { attrs: { "data-fuyu-hit-overlay": "capture" } });
  const offscreen = node([1400, 100, 100, 100], [], { attrs: { "data-fuyu-hit-overlay": "" } });
  const edge = node([1200, 760, 200, 100], [], { attrs: { "data-fuyu-hit-overlay": "" } });
  assert.deepEqual(measureOverlayHits(scope([hidden, offscreen, edge]), VIEW), {
    rects: [{ x: 1200, y: 760, width: 80, height: 40 }],
    capture: false,
  });
});

test("without overlays the reported rects are exactly the cards", () => {
  const cards = [{ x: 10, y: 10, width: 200, height: 120 }];
  const hits = measureOverlayHits(scope([]), VIEW);
  assert.deepEqual(combineHitRects(cards, hits, VIEW), cards);
});

test("sameHitRects lets the observer skip a report only when nothing moved", () => {
  const rects = [{ x: 1, y: 2, width: 3, height: 4 }];
  assert.equal(sameHitRects(rects, [{ x: 1, y: 2, width: 3, height: 4 }]), true);
  assert.equal(sameHitRects(rects, [{ x: 1, y: 2, width: 3, height: 5 }]), false);
  assert.equal(sameHitRects(rects, []), false);
});
