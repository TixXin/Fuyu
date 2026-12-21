import assert from "node:assert/strict";
import test from "node:test";
import {
  isDesktopSlotPointHost,
  resolveNeededDesktopPlugins,
  selectDesktopClients,
} from "../../../src/desktop/ui/features/plugin-kernel/desktopRuntimeFilter.ts";

test("resolveNeededDesktopPlugins always activates desktop slotPoint host even with zero external widgets placed", () => {
  const baseEntry = {
    id: "@fuyu/base-desktop-widgets#desktop",
    plugin: "@fuyu/base-desktop-widgets",
    window: "desktop",
    path: "/plugins/@fuyu/base-desktop-widgets/dist/desktop.js",
    version: "1",
    official: true,
    slotPoints: {
      "desktop.widget/v1": { surface: "desktop", kind: "list" },
    },
  };
  const weatherEntry = {
    id: "@fuyu/weather#desktop",
    plugin: "@fuyu/weather",
    window: "desktop",
    path: "/plugins/@fuyu/weather/dist/desktop.js",
    version: "1",
    official: true,
    slots: ["desktop.widget/v1"],
  };

  assert.equal(isDesktopSlotPointHost(baseEntry), true);
  assert.equal(isDesktopSlotPointHost(weatherEntry), false);

  const builtinOnly = resolveNeededDesktopPlugins(
    [{ widgetId: "todos" }],
    {
      builtinWidgetIds: new Set(["todos", "system-status"]),
      clients: [baseEntry, weatherEntry],
      dormant: [],
    },
  );
  assert.deepEqual([...builtinOnly.activePlugins], ["@fuyu/base-desktop-widgets"]);
  assert.deepEqual(
    selectDesktopClients([baseEntry, weatherEntry], builtinOnly.activePlugins).map((c) => c.plugin),
    ["@fuyu/base-desktop-widgets"],
  );

  const withWeather = resolveNeededDesktopPlugins(
    [{ widgetId: "todos" }, { widgetId: "weather", pluginId: "@fuyu/weather" }],
    {
      builtinWidgetIds: new Set(["todos", "system-status"]),
      clients: [baseEntry, weatherEntry],
      dormant: [],
    },
  );
  assert.deepEqual(
    [...withWeather.activePlugins].sort(),
    ["@fuyu/base-desktop-widgets", "@fuyu/weather"],
  );
});
