import assert from "node:assert/strict";
import test from "node:test";
import { desktopRectsCollide, resolveDesktopLayout } from "../../../src/desktop/ui/features/desktop-widgets/arrange.ts";
import {
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  addDesktopWidgetInstance,
  defaultDesktopWidgetItems,
  desktopWidgetDimensions,
  moveDesktopWidgetToMonitor,
  placeStarterWidgets,
  resetDesktopWidgetLayout,
  toggleDesktopWidget,
} from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";

const main = { key: "0,0:1920x1080", isPrimary: true, workWidth: 1920, workHeight: 1032 };
const second = { key: "1920,0:3840x2160", isPrimary: false, workWidth: 2560, workHeight: 1392 };
const small = { key: "-1366,0:1366x768", isPrimary: false, workWidth: 1092.8, workHeight: 576 };
const monitors = [main, second, small];
const withWidgets = (widgets, monitorKey = null) => ({ ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, monitorKey, widgets });
const rectOf = (item) => ({ x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) });
const rightGap = (item, monitor) => monitor.workWidth - item.x - rectOf(item).width;

test("a widget added from settings goes to the right edge of its display, whatever the display's size and scaling", () => {
  for (const monitor of monitors) {
    const added = toggleDesktopWidget(withWidgets([], monitor.key), "weather", true, undefined, undefined, undefined, monitors).widgets[0];
    const gap = rightGap(added, monitor);
    assert.ok(gap >= 16 && gap < 48, `${monitor.key}: ${gap}`);
    assert.ok(added.y + rectOf(added).height <= monitor.workHeight);
  }
});

test("resetting the layout lines the cards up on the real display and keeps every one of them on it", () => {
  const settings = withWidgets(["todos", "weather", "timer", "month-calendar"].map((id) => ({ id, size: "m", x: 32, y: 32 })));
  for (const monitor of monitors) {
    const { widgets } = resetDesktopWidgetLayout({ ...settings, monitorKey: monitor.key }, undefined, undefined, monitors);
    assert.equal(widgets.length, 4);
    assert.ok(rightGap(widgets[0], monitor) < 48);
    for (const item of widgets) {
      assert.ok(rightGap(item, monitor) >= 0 && item.y + rectOf(item).height <= monitor.workHeight, `${monitor.key} ${item.id}`);
    }
  }
});

test("without the size of the display the old assumed canvas still applies", () => {
  const unknown = [{ key: main.key, isPrimary: true }];
  const expected = addDesktopWidgetInstance(withWidgets([]), "weather", undefined, 1280, 800).widgets[0];
  assert.deepEqual(toggleDesktopWidget(withWidgets([]), "weather", true, undefined, undefined, undefined, unknown).widgets[0], { ...expected });
});

test("starter widgets that were never moved go to the right edge, and moved ones stay", () => {
  const placed = placeStarterWidgets(withWidgets(defaultDesktopWidgetItems()), monitors).widgets;
  assert.ok(rightGap(placed[0], main) < 48);
  const moved = withWidgets(defaultDesktopWidgetItems().map((item, index) => (index === 0 ? { ...item, x: 32 } : item)));
  assert.equal(placeStarterWidgets(moved, monitors), moved);
});

test("moving the starter widgets to the edge keeps everything else that was set on them", () => {
  const custom = defaultDesktopWidgetItems().map((item, index) => ({ ...item, appearance: { material: "liquid-glass", opacity: 60 }, config: { list: index }, ...(index === 1 ? { hidden: true } : {}) }));
  const settings = withWidgets(custom);
  const placed = placeStarterWidgets(settings, monitors).widgets;
  assert.deepEqual(placed.map((item) => item.x), [1568, 1568]);
  assert.deepEqual(placed.map(({ x: _x, y: _y, ...rest }) => rest), custom.map(({ x: _x, y: _y, ...rest }) => rest));
  assert.equal(placeStarterWidgets(settings, [{ ...main, workWidth: 1280, workHeight: 688 }]), settings);
});

test("a card brought to another display makes way for the cards already there", () => {
  const resident = { id: "weather", size: "m", x: 64, y: 64, monitorKey: second.key };
  const settings = withWidgets([{ id: "todos", size: "m", x: 64, y: 64, monitorKey: main.key }, resident]);
  const canvas = { width: second.workWidth, height: second.workHeight };
  const dropped = moveDesktopWidgetToMonitor(settings, "todos", second.key, monitors, canvas, { x: 80, y: 80 });
  const sent = moveDesktopWidgetToMonitor(settings, "todos", second.key, monitors);
  for (const { widgets } of [dropped, sent]) {
    const [todos, weather] = widgets;
    assert.equal(todos.monitorKey, second.key);
    assert.equal(desktopRectsCollide(rectOf(todos), rectOf(weather)), false);
    const shown = resolveDesktopLayout(widgets.map((item) => ({ id: item.id, rect: rectOf(item) })), canvas);
    assert.deepEqual(shown.get("weather"), rectOf(resident));
  }
});

test("a card sent to a smaller display and back returns to where it was", () => {
  const settings = withWidgets([{ id: "todos", size: "m", x: 1568, y: 800, monitorKey: main.key }]);
  const away = moveDesktopWidgetToMonitor(settings, "todos", small.key, monitors);
  assert.equal(away.widgets[0].monitorKey, small.key);
  const back = moveDesktopWidgetToMonitor(away, "todos", main.key, monitors);
  assert.deepEqual([back.widgets[0].x, back.widgets[0].y, back.widgets[0].monitorKey], [1568, 800, main.key]);
});
