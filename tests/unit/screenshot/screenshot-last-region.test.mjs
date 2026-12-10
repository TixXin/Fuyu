import assert from "node:assert/strict";
import test from "node:test";
import { lastRegionFor } from "../../../src/desktop/ui/features/screenshot/lastRegion.ts";
import { autoAfterSelect, DEFAULT_SCREENSHOT_SETTINGS, DEFAULT_SHORTCUTS, SHORTCUT_ACTIONS } from "../../../src/desktop/ui/features/screenshot/settings.ts";

const saved = { window: "screenshot-0", width: 1920, height: 1080, rect: { x: 100, y: 200, width: 640, height: 360 } };

test("the last region comes back only on the same screen at the same size", () => {
  assert.deepEqual(lastRegionFor(saved, "screenshot-0", 1920, 1080), saved.rect);
  assert.equal(lastRegionFor(saved, "screenshot-1", 1920, 1080), null, "another monitor starts empty");
  assert.equal(lastRegionFor(saved, "screenshot-0", 2560, 1440), null, "a changed resolution starts empty");
  assert.equal(lastRegionFor(null, "screenshot-0", 1920, 1080), null, "before the first screenshot there is nothing");
});

test("a broken or out-of-screen last region is ignored rather than drawn", () => {
  assert.equal(lastRegionFor({ ...saved, rect: { x: 1800, y: 0, width: 640, height: 360 } }, "screenshot-0", 1920, 1080), null);
  assert.equal(lastRegionFor({ ...saved, rect: { x: 0, y: 0, width: 2, height: 2 } }, "screenshot-0", 1920, 1080), null);
  assert.equal(lastRegionFor({ ...saved, rect: { x: -1, y: 0, width: 50, height: 50 } }, "screenshot-0", 1920, 1080), null);
  assert.equal(lastRegionFor({ ...saved, rect: { x: 1.5, y: 0, width: 50, height: 50 } }, "screenshot-0", 1920, 1080), null);
  assert.equal(lastRegionFor({ ...saved, rect: "0,0,50,50" }, "screenshot-0", 1920, 1080), null);
});

test("the last-region shortcut is off by default and follows After choosing a region like a plain screenshot", () => {
  assert.ok(SHORTCUT_ACTIONS.includes("last"));
  assert.equal(DEFAULT_SHORTCUTS.last, "");
  assert.equal(autoAfterSelect("last", { ...DEFAULT_SCREENSHOT_SETTINGS, afterSelect: "copy" }), "copy");
  assert.equal(autoAfterSelect("last", DEFAULT_SCREENSHOT_SETTINGS), null);
});
