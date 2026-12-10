import assert from "node:assert/strict";
import test from "node:test";
import {
  addDesktopWidgetInstance,
  clampDesktopOpacity,
  clampDesktopWidgetPosition,
  cycleDesktopWidgetSize,
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_GRID_STEP,
  nextMonitorKey,
  normalizeDesktopWidgetsSettings,
  removeDesktopWidgetInstance,
  requestedMonitorKeys,
  resetDesktopWidgetLayout,
  resolveWidgetMonitorKey,
  setDesktopWidgetMonitor,
  snapToDesktopGrid,
  toggleDesktopWidget,
  updateDesktopWidgetAppearance,
  updateDesktopWidgetConfig,
  updateDesktopWidgetDimensions,
  updateDesktopWidgetPosition,
  widgetIdOf,
  widgetsForMonitor,
} from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";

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
  assert.equal(clampDesktopOpacity(-10), 0);
  assert.equal(clampDesktopOpacity(10), 10);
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
  assert.equal(normalized.opacity, 20);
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

test("multi-monitor card placement remembers screen, falls back on unplug, and restores on replug", () => {
  const primary = { key: "0,0:1920x1080", isPrimary: true };
  const secondary = { key: "1920,0:2560x1440", isPrimary: false };
  const both = [primary, secondary];
  const unplugged = [primary];

  let settings = normalizeDesktopWidgetsSettings({
    enabled: true,
    monitorKey: null,
    locked: false,
    opacity: 84,
    widgets: [
      { id: "todos", size: "m", x: 32, y: 32, monitorKey: " 0,0:1920x1080 " },
      { id: "weather", size: "m", x: 64, y: 64, monitorKey: "1920,0:2560x1440" },
      { id: "timer", size: "s", x: 96, y: 96, monitorKey: "   " },
    ],
  });

  assert.equal(settings.widgets[0].monitorKey, primary.key);
  assert.equal(settings.widgets[1].monitorKey, secondary.key);
  assert.equal(settings.widgets[2].monitorKey, undefined);
  assert.deepEqual(requestedMonitorKeys(settings), [primary.key, secondary.key, ""]);

  assert.deepEqual(
    widgetsForMonitor(settings, primary.key, both).map((item) => item.id),
    ["todos", "timer"],
  );
  assert.deepEqual(
    widgetsForMonitor(settings, secondary.key, both).map((item) => item.id),
    ["weather"],
  );

  assert.deepEqual(
    widgetsForMonitor(settings, primary.key, unplugged).map((item) => item.id),
    ["todos", "weather", "timer"],
  );
  assert.equal(settings.widgets[1].monitorKey, secondary.key);
  assert.equal(resolveWidgetMonitorKey(settings.widgets[1], null, unplugged), primary.key);

  assert.deepEqual(
    widgetsForMonitor(settings, secondary.key, both).map((item) => item.id),
    ["weather"],
  );
  assert.deepEqual(
    widgetsForMonitor(settings, primary.key, both).map((item) => item.id),
    ["todos", "timer"],
  );

  assert.equal(nextMonitorKey(primary.key, both), secondary.key);
  assert.equal(nextMonitorKey(secondary.key, both), primary.key);
  settings = setDesktopWidgetMonitor(settings, "todos", secondary.key, 2560, 1440);
  assert.equal(settings.widgets[0].monitorKey, secondary.key);
});

test("multi-instance cards, free resizing, per-card appearance, and config normalize and persist cleanly", () => {
  let state = normalizeDesktopWidgetsSettings(null);
  state = addDesktopWidgetInstance(state, "weather", "m", 1280, 800);
  state = addDesktopWidgetInstance(state, "weather", "s", 1280, 800);
  const weatherInstances = state.widgets.filter((item) => widgetIdOf(item) === "weather");
  assert.equal(weatherInstances.length, 2);
  assert.equal(weatherInstances[0].id, "weather");
  assert.equal(weatherInstances[1].id, "weather#2");
  assert.equal(weatherInstances[1].widgetId, "weather");

  state = updateDesktopWidgetDimensions(state, "weather#2", 355, 215, 1280, 800, { minWidth: 160, minHeight: 112 });
  const resized = state.widgets.find((item) => item.id === "weather#2");
  assert.equal(resized?.width, 352);
  assert.equal(resized?.height, 208);

  state = updateDesktopWidgetAppearance(state, "weather#2", {
    material: "image",
    opacity: 0,
    blur: 18,
    image: {
      grantId: "0123456789abcdef",
      mode: "folder",
      label: "Wallpapers",
      fit: "cover",
      intervalSec: 60,
      order: "shuffle",
      scrim: 32,
      blur: 4,
    },
  });
  state = updateDesktopWidgetConfig(state, "weather#2", { style: "minimal", hour12: true });

  const reparsed = normalizeDesktopWidgetsSettings(JSON.parse(JSON.stringify(state)));
  const card = reparsed.widgets.find((item) => item.id === "weather#2");
  assert.equal(card?.appearance?.material, "image");
  assert.equal(card?.appearance?.opacity, 0);
  assert.equal(card?.appearance?.image?.grantId, "0123456789abcdef");
  assert.equal(card?.appearance?.image?.order, "shuffle");
  assert.deepEqual(card?.config, { style: "minimal", hour12: true });

  state = removeDesktopWidgetInstance(reparsed, "weather#2");
  assert.equal(state.widgets.some((item) => item.id === "weather#2"), false);
  assert.equal(state.widgets.some((item) => item.id === "weather"), true);
});
