import assert from "node:assert/strict";
import test from "node:test";
import { desktopRectsCollide } from "../../../src/desktop/ui/features/desktop-widgets/arrange.ts";
import {
  createBoundsRateLimiter,
  initialDesktopRect,
  resolveDesktopBoundsRequest,
} from "../../../src/desktop/ui/features/desktop-widgets/bounds.ts";
import {
  addDesktopWidgetInstance,
  normalizeDesktopWidgetsSettings,
  updateDesktopWidgetPosition,
} from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";

const CANVAS = { width: 1280, height: 800 };
const CURRENT = { x: 32, y: 32, width: 240, height: 160 };
const RESIZABLE = { minWidth: 160, minHeight: 112, maxWidth: 480, maxHeight: 320, step: 16 };

function ask(patch, overrides = {}) {
  return resolveDesktopBoundsRequest({
    current: CURRENT,
    patch,
    others: [],
    canvas: CANVAS,
    bounds: RESIZABLE,
    permitted: true,
    locked: false,
    allowed: () => true,
    ...overrides,
  });
}

test("requestBounds is refused without desktop:bounds, while locked, and when over the rate limit", () => {
  assert.deepEqual(ask({ x: 400 }, { permitted: false }), { applied: false, reason: "permission-undeclared", rect: CURRENT });
  assert.deepEqual(ask({ x: 400 }, { locked: true }), { applied: false, reason: "locked", rect: CURRENT });
  assert.deepEqual(ask({ x: 400 }, { allowed: () => false }), { applied: false, reason: "rate-limited", rect: CURRENT });
});

test("the rate limiter allows 10 calls per card every 10 seconds", () => {
  const limiter = createBoundsRateLimiter();
  for (let i = 0; i < 10; i += 1) assert.equal(limiter.take("a", 1000 + i), true);
  assert.equal(limiter.take("a", 1500), false);
  assert.equal(limiter.take("b", 1500), true);
  assert.equal(limiter.take("a", 11_001), true);
});

test("a request for free space on the grid is applied as asked", () => {
  assert.deepEqual(ask({ x: 400, y: 96, width: 320, height: 192 }), {
    applied: true,
    rect: { x: 400, y: 96, width: 320, height: 192 },
  });
});

test("sizes outside the resizable bounds and off-grid spots are clamped", () => {
  const big = ask({ width: 900, height: 50 });
  assert.equal(big.applied, true);
  assert.equal(big.reason, "clamped");
  assert.deepEqual(big.rect, { x: 32, y: 32, width: 480, height: 112 });
  const fixed = ask({ width: 320 }, { bounds: null });
  assert.equal(fixed.reason, "clamped");
  assert.equal(fixed.rect.width, CURRENT.width);
});

test("a request that would overlap another card is moved off it, or refused when there is no room", () => {
  const other = { x: 400, y: 32, width: 320, height: 176 };
  const moved = ask({ x: 420, y: 40 }, { others: [other] });
  assert.equal(moved.applied, true);
  assert.equal(moved.reason, "clamped");
  assert.equal(desktopRectsCollide(moved.rect, other, 16), false);

  const tiny = { width: 300, height: 220 };
  const wall = { x: 16, y: 16, width: 268, height: 188 };
  const refused = ask({ x: 40 }, { canvas: tiny, others: [wall], current: { x: 16, y: 16, width: 128, height: 96 } });
  assert.deepEqual(refused, { applied: false, reason: "overlap-rejected", rect: { x: 16, y: 16, width: 128, height: 96 } });
});

test("defaultDimensions and defaultAnchor place a new card and keep it off other cards", () => {
  const current = { x: 928, y: 32, width: 320, height: 176 };
  const topLeft = initialDesktopRect({ current, defaultDimensions: { width: 250, height: 170 }, defaultAnchor: "top-left", bounds: RESIZABLE, others: [], canvas: CANVAS });
  assert.deepEqual(topLeft, { x: 32, y: 32, width: 256, height: 176 });
  const bottomRight = initialDesktopRect({ current, defaultAnchor: "bottom-right", others: [], canvas: CANVAS });
  assert.deepEqual(bottomRight, { x: 928, y: 592, width: 320, height: 176 });
  const blocker = { x: 32, y: 32, width: 320, height: 176 };
  const avoided = initialDesktopRect({ current, defaultAnchor: "top-left", others: [blocker], canvas: CANVAS });
  assert.equal(desktopRectsCollide(avoided, blocker, 16), false);
  assert.deepEqual(initialDesktopRect({ current, others: [], canvas: CANVAS }), current);
});

test("a newly added card is marked fresh until it is placed, and the mark survives a reload", () => {
  const base = normalizeDesktopWidgetsSettings({ enabled: true, widgets: [] });
  const added = addDesktopWidgetInstance(base, "@ann/pin", "m", CANVAS.width, CANVAS.height);
  assert.equal(added.widgets[0].fresh, true);
  assert.equal(normalizeDesktopWidgetsSettings(JSON.parse(JSON.stringify(added))).widgets[0].fresh, true);
  const placed = updateDesktopWidgetPosition(added, added.widgets[0].id, 64, 64, CANVAS.width, CANVAS.height);
  assert.equal("fresh" in placed.widgets[0], false);
});
