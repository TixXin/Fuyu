import assert from "node:assert/strict";
import test from "node:test";
import {
  addDesktopWidgetInstance,
  clampDesktopOpacity,
  clampDesktopWidgetPosition,
  computeResizedRect,
  cycleDesktopWidgetSize,
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_GRID_STEP,
  DESKTOP_RESIZE_DIRECTIONS,
  nextMonitorKey,
  normalizeDesktopWidgetsSettings,
  removeDesktopWidgetInstance,
  requestedMonitorKeys,
  resetDesktopWidgetLayout,
  isOnHomeMonitor,
  monitorKeyForCopy,
  resolveWidgetMonitorKey,
  setDesktopWidgetMonitor,
  snapToDesktopGrid,
  toggleDesktopWidget,
  updateDesktopWidgetAppearance,
  updateDesktopWidgetConfig,
  updateDesktopWidgetDimensions,
  updateDesktopWidgetPosition,
  updateDesktopWidgetRect,
  widgetIdOf,
  widgetsForMonitor,
} from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";
import { parseDesktopWidgetsSettings as parseBasePluginSettings } from "../../../plugins/v3/official/base-desktop-widgets/src/model.ts";
import { resolveDisplayByMonitorKey } from "../../../src/desktop/ui/features/desktop-widgets/serviceDisplays.ts";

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

test("iOS style presets survive a save in the app and in the base plugin, and other values fall back to plain materials", () => {
  const layout = (appearance) => JSON.stringify({ enabled: true, opacity: 84, widgets: [{ id: "todos", size: "m", x: 32, y: 32, appearance }] });
  const savers = [
    (appearance) => normalizeDesktopWidgetsSettings(JSON.parse(layout(appearance))).widgets[0].appearance,
    (appearance) => parseBasePluginSettings(layout(appearance)).widgets[0].appearance,
  ];
  for (const save of savers) {
    const solid = { material: "solid", preset: "ios-solid", opacity: 100 };
    const glass = { material: "liquid-glass", preset: "ios-glass", opacity: 40, blur: 30 };
    assert.deepEqual(save(solid), solid);
    assert.deepEqual(save(glass), glass);
    assert.deepEqual(save({ material: "solid", opacity: 84 }), { material: "solid", opacity: 84 });
    assert.deepEqual(save({ ...solid, preset: "from-a-newer-version" }), { material: "solid", opacity: 100 });
    assert.deepEqual(save({ ...solid, material: "frameless" }), { material: "frameless", opacity: 100 });
    assert.equal(save(undefined), undefined);
  }
});

test("computeResizedRect supports all 8 directions, keeps opposite edges pinned, and enforces bounds", () => {
  assert.equal(DESKTOP_RESIZE_DIRECTIONS.length, 8);
  const origin = { x: 208, y: 160, width: 320, height: 176 };
  const viewport = { width: 1280, height: 800 };
  const bounds = { minWidth: 160, minHeight: 112, maxWidth: 480, maxHeight: 320, step: 16 };

  const east = computeResizedRect(origin, "e", 34, 50, viewport, bounds);
  assert.deepEqual(east, { x: 208, y: 160, width: 352, height: 176 });

  const west = computeResizedRect(origin, "w", -34, 0, viewport, bounds);
  assert.deepEqual(west, { x: 176, y: 160, width: 352, height: 176 });
  assert.equal(west.x + west.width, origin.x + origin.width);

  const westMin = computeResizedRect(origin, "w", 300, 0, viewport, bounds);
  assert.deepEqual(westMin, { x: 368, y: 160, width: 160, height: 176 });
  assert.equal(westMin.x + westMin.width, origin.x + origin.width);

  const north = computeResizedRect(origin, "n", 0, -34, viewport, bounds);
  assert.deepEqual(north, { x: 208, y: 128, width: 320, height: 208 });
  assert.equal(north.y + north.height, origin.y + origin.height);

  const nw = computeResizedRect(origin, "nw", -48, -32, viewport, bounds);
  assert.deepEqual(nw, { x: 160, y: 128, width: 368, height: 208 });
  assert.equal(nw.x + nw.width, origin.x + origin.width);
  assert.equal(nw.y + nw.height, origin.y + origin.height);

  const ne = computeResizedRect(origin, "ne", 64, -32, viewport, bounds);
  assert.deepEqual(ne, { x: 208, y: 128, width: 384, height: 208 });
  assert.equal(ne.y + ne.height, origin.y + origin.height);

  const sw = computeResizedRect(origin, "sw", -32, 48, viewport, bounds);
  assert.deepEqual(sw, { x: 176, y: 160, width: 352, height: 224 });
  assert.equal(sw.x + sw.width, origin.x + origin.width);

  const se = computeResizedRect(origin, "se", 400, 400, viewport, bounds);
  assert.deepEqual(se, { x: 208, y: 160, width: 480, height: 320 });

  const clampedLeft = computeResizedRect({ x: 32, y: 32, width: 208, height: 144 }, "w", -200, 0, viewport, { maxWidth: 480 });
  assert.equal(clampedLeft.x, DESKTOP_CANVAS_MARGIN);
  assert.equal(clampedLeft.x + clampedLeft.width, 32 + 208);

  const smooth = computeResizedRect(origin, "nw", -13, -9, viewport, bounds, { snap: false });
  assert.deepEqual(smooth, { x: 195, y: 151, width: 333, height: 185 });

  let state = normalizeDesktopWidgetsSettings(null);
  state = updateDesktopWidgetRect(state, "todos", nw, viewport.width, viewport.height, bounds);
  const updated = state.widgets.find((item) => item.id === "todos");
  assert.equal(updated?.x, 160);
  assert.equal(updated?.y, 128);
  assert.equal(updated?.width, 368);
  assert.equal(updated?.height, 208);
});

test("duplicating a widget on a second display keeps the copy on that display", () => {
  const second = "1920,0:2560x1440";
  const source = { id: "weather", size: "m", x: 32, y: 32, monitorKey: second };
  const settings = { ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, monitorKey: "0,0:1920x1080", widgets: [source] };

  const next = addDesktopWidgetInstance(settings, "weather", "m", 2560, 1440, undefined, second);

  const copy = next.widgets.find((item) => item.id !== source.id);
  assert.equal(copy.monitorKey, second);
  assert.notDeepEqual([copy.x, copy.y], [source.x, source.y]);
});

test("a second display that changed resolution keeps its widgets, and twin displays are never mixed up", () => {
  const primary = { key: "0,0:1920x1080", isPrimary: true };
  const left = { key: "-1920,0:1920x1080", isPrimary: false };
  const right = { key: "1920,0:1920x1080", isPrimary: false };
  const rightResized = { key: "1920,0:1280x720", isPrimary: false };
  const settings = {
    ...DEFAULT_DESKTOP_WIDGETS_SETTINGS,
    widgets: [
      { id: "todos", size: "m", x: 32, y: 32, monitorKey: left.key },
      { id: "weather", size: "m", x: 32, y: 32, monitorKey: right.key },
    ],
  };
  const idsOn = (canvas, monitors) => widgetsForMonitor(settings, canvas.key, monitors).map((item) => item.id);

  const resized = [primary, left, rightResized];
  assert.deepEqual(idsOn(rightResized, resized), ["weather"]);
  assert.deepEqual(idsOn(left, resized), ["todos"]);
  assert.deepEqual(idsOn(primary, resized), []);
  assert.equal(isOnHomeMonitor(settings.widgets[1], null, rightResized.key, resized), true);
  assert.equal(settings.widgets[1].monitorKey, right.key);

  assert.deepEqual(idsOn(primary, [primary, left]), ["weather"]);
  assert.equal(isOnHomeMonitor(settings.widgets[1], null, primary.key, [primary, left]), false);

  const overlapping = [primary, rightResized, { key: "1920,0:2560x1440", isPrimary: false }];
  assert.deepEqual(idsOn(primary, overlapping), ["todos", "weather"]);

  const displays = resized.map(({ key, isPrimary }) => ({
    id: `id ${key}`, monitorKey: key, name: null, primary: isPrimary, scaleFactor: 1,
    bounds: { x: 0, y: 0, width: 1, height: 1 }, workArea: { x: 0, y: 0, width: 1, height: 1 },
    logicalWorkWidth: 1280, logicalWorkHeight: 720,
  }));
  assert.equal(resolveDisplayByMonitorKey(right.key, null, displays).monitorKey, rightResized.key);
});

test("a copy is placed around the cards of its own display only", () => {
  const primary = { key: "0,0:1920x1080", isPrimary: true };
  const second = { key: "1920,0:2560x1440", isPrimary: false };
  const monitors = [primary, second];
  const free = addDesktopWidgetInstance(
    { ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, widgets: [] }, "weather", "m", 1920, 1080, undefined, second.key, monitors,
  ).widgets[0];
  const corner = { size: "m", x: free.x, y: free.y };
  const copyOn = (widgets, monitorKey) => addDesktopWidgetInstance(
    { ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, widgets }, "weather", "m", 1920, 1080, undefined, monitorKey, monitors,
  ).widgets.at(-1);

  const elsewhere = copyOn([
    { id: "todos", ...corner, monitorKey: primary.key },
    { id: "timer", ...corner, monitorKey: second.key, hidden: true },
  ], second.key);
  assert.deepEqual([elsewhere.x, elsewhere.y], [free.x, free.y]);

  const beside = copyOn([{ id: "todos", ...corner }], primary.key);
  assert.notDeepEqual([beside.x, beside.y], [free.x, free.y]);

  assert.equal(monitorKeyForCopy({ monitorKey: second.key }, null, primary.key), primary.key);
  assert.equal(monitorKeyForCopy({ monitorKey: second.key }, null, null), second.key);
  assert.equal(monitorKeyForCopy({}, null, primary.key), null);
});

test("switching a widget on places it around the cards already on that display, however their display is stored", () => {
  const primary = { key: "0,0:1920x1080", isPrimary: true };
  const resized = { key: "1920,0:3840x2160", isPrimary: false };
  const monitors = [primary, resized];
  const switchOn = (monitorKey, widgets) => toggleDesktopWidget(
    { ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, monitorKey, widgets }, "weather", true, undefined, undefined, undefined, monitors,
  ).widgets.at(-1);
  const free = switchOn(null, []);
  const corner = { id: "todos", size: "m", x: free.x, y: free.y };

  for (const [monitorKey, storedKey] of [[null, primary.key], ["1920,0:2560x1440", resized.key]]) {
    const added = switchOn(monitorKey, [{ ...corner, monitorKey: storedKey }]);
    assert.notDeepEqual([added.x, added.y], [free.x, free.y], `display ${monitorKey}`);
  }
  const elsewhere = switchOn(null, [{ ...corner, monitorKey: resized.key }]);
  assert.deepEqual([elsewhere.x, elsewhere.y], [free.x, free.y]);
});
