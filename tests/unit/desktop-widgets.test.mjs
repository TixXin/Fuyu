import assert from "node:assert/strict";
import test from "node:test";
import {
  clampDesktopOpacity,
  clampDesktopWidgetPosition,
  cycleDesktopWidgetSize,
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_GRID_STEP,
  normalizeDesktopWidgetsSettings,
  resetDesktopWidgetLayout,
  snapToDesktopGrid,
  toggleDesktopWidget,
  updateDesktopWidgetPosition,
} from "../../src/features/desktop-widgets/layout.ts";

test("desktop widgets default to disabled with sensible starter layout and opacity", () => {
  assert.equal(DEFAULT_DESKTOP_WIDGETS_SETTINGS.enabled, false);
  assert.equal(DEFAULT_DESKTOP_WIDGETS_SETTINGS.monitorKey, null);
  assert.equal(DEFAULT_DESKTOP_WIDGETS_SETTINGS.locked, false);
  assert.equal(DEFAULT_DESKTOP_WIDGETS_SETTINGS.opacity, 84);
  assert.deepEqual(
    DEFAULT_DESKTOP_WIDGETS_SETTINGS.widgets.map((item) => item.id),
    ["todos", "system-status"],
  );
});

test("snapToDesktopGrid and clampDesktopWidgetPosition keep cards aligned and inside canvas", () => {
  assert.equal(snapToDesktopGrid(23), 16);
  assert.equal(snapToDesktopGrid(24), 32);
  assert.equal(snapToDesktopGrid(Number.NaN), DESKTOP_CANVAS_MARGIN);
  assert.equal(clampDesktopOpacity(10), 40);
  assert.equal(clampDesktopOpacity(120), 100);
  assert.equal(clampDesktopOpacity(73.4), 73);

  const clamped = clampDesktopWidgetPosition(5000, -50, "m", 1280, 720);
  assert.equal(clamped.x % DESKTOP_GRID_STEP, 0);
  assert.equal(clamped.y, DESKTOP_CANVAS_MARGIN);
  assert.ok(clamped.x + 320 <= 1280 - DESKTOP_CANVAS_MARGIN);
});

test("normalizeDesktopWidgetsSettings sanitizes corrupted, duplicate, and unknown values", () => {
  const normalized = normalizeDesktopWidgetsSettings({
    enabled: true,
    monitorKey: "  0,0:1920x1080  ",
    locked: true,
    opacity: 20,
    widgets: [
      { id: "todos", size: "l", x: 35, y: 50 },
      { id: "todos", size: "s", x: 100, y: 100 },
      { id: "", size: "m", x: 0, y: 0 },
      { id: "weather", size: "bogus", x: -40, y: 65 },
    ],
  });

  assert.equal(normalized.enabled, true);
  assert.equal(normalized.monitorKey, "0,0:1920x1080");
  assert.equal(normalized.locked, true);
  assert.equal(normalized.opacity, 40);
  assert.deepEqual(normalized.widgets, [
    { id: "todos", size: "l", x: 32, y: 48 },
    { id: "weather", size: "m", x: 0, y: 64 },
  ]);
});

test("toggleDesktopWidget, updateDesktopWidgetPosition, cycleDesktopWidgetSize, and reset work predictably", () => {
  let state = normalizeDesktopWidgetsSettings(null);
  state = toggleDesktopWidget(state, "weather", true, 1280, 800);
  assert.ok(state.widgets.some((item) => item.id === "weather"));

  state = updateDesktopWidgetPosition(state, "weather", 150, 210, 1280, 800);
  const moved = state.widgets.find((item) => item.id === "weather");
  assert.deepEqual(moved, { id: "weather", size: "m", x: 144, y: 208 });

  state = cycleDesktopWidgetSize(state, "weather", ["s", "m", "l"], 1280, 800);
  assert.equal(state.widgets.find((item) => item.id === "weather")?.size, "l");

  state = toggleDesktopWidget(state, "system-status", false);
  assert.equal(state.widgets.some((item) => item.id === "system-status"), false);

  const reset = resetDesktopWidgetLayout(state, 1280, 800);
  assert.deepEqual(
    reset.widgets.map((item) => item.id),
    ["todos", "weather"],
  );
  assert.ok(reset.widgets[0].y < reset.widgets[1].y);
});
