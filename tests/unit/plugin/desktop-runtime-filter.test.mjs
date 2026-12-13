import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createLoader, createSlots } from "@fuyu/plugin-base/client";
import {
  isDesktopCapableClient,
  resolveNeededDesktopPlugins,
  selectDesktopClients,
} from "../../../src/desktop/ui/features/plugin-kernel/desktopRuntimeFilter.ts";
import {
  dormantDesktopWidgets,
  dormantSectionOwners,
  registerClientWaker,
  resetDormantSlotsForTests,
  updateDormantSlots,
  wakePluginClient,
} from "../../../src/desktop/ui/features/plugin-kernel/dormantSlots.ts";

afterEach(() => {
  resetDormantSlotsForTests();
});

const BUILTINS = new Set(["todos", "next-meeting", "month-calendar", "timer", "stopwatch", "system-status"]);

function clientEntry(plugin, { window = "island", slots = [], desktopWidgets = undefined } = {}) {
  return {
    id: `${plugin}#${window}`,
    plugin,
    window,
    path: `packages/${plugin}/${window}.js`,
    version: "1",
    token: `tok-${plugin}`,
    ...(slots.length ? { slots } : {}),
    ...(desktopWidgets ? { desktopWidgets } : {}),
  };
}

function dormantEntry(plugin, { windows = ["island"], slots = [], desktopWidgets = undefined } = {}) {
  return {
    plugin,
    displayName: { "zh-CN": plugin, en: plugin },
    icon: "icon.png",
    windows,
    slots,
    ...(desktopWidgets ? { desktopWidgets } : {}),
  };
}

test("desktop runtime loads 0 external plugins when monitor only has built-in widgets", () => {
  const clients = [
    clientEntry("@fuyu/calculator", { slots: ["island.page/v1", "settings.section/v1"] }),
    clientEntry("@fuyu/alarm", { slots: ["island.page/v1", "island.collapsed/v1"] }),
    clientEntry("@fuyu/world-clock", { slots: ["island.page/v1", "desktop.widget/v1"] }),
    clientEntry("@fuyu/weather", { slots: ["island.page/v1", "island.widget/v1"], desktopWidgets: { defaultSize: "m" } }),
  ];
  const placed = [{ widgetId: "todos" }, { widgetId: "system-status" }];
  const { activePlugins, wakePlugins } = resolveNeededDesktopPlugins(placed, {
    builtinWidgetIds: BUILTINS,
    clients,
    dormant: [],
  });
  assert.equal(activePlugins.size, 0);
  assert.equal(wakePlugins.size, 0);
  assert.deepEqual(selectDesktopClients(clients, activePlugins), []);
  assert.equal(isDesktopCapableClient(clients[0]), false);
  assert.equal(isDesktopCapableClient(clients[1]), false);
  assert.equal(isDesktopCapableClient(clients[2]), true);
  assert.equal(isDesktopCapableClient(clients[3]), true);
});

test("multi-monitor desktop canvases only load plugins placed on each screen and never load island-only plugins", () => {
  const islandOnly = Array.from({ length: 20 }, (_, index) =>
    clientEntry(`@fuyu/island-tool-${index}`, { slots: ["island.page/v1", "island.collapsed/v1", "settings.section/v1"] }),
  );
  const desktopPlugins = [
    clientEntry("@fuyu/world-clock", { slots: ["island.page/v1", "desktop.widget/v1"] }),
    clientEntry("@fuyu/weather", { slots: ["island.page/v1", "island.widget/v1"], desktopWidgets: { defaultSize: "m" } }),
    clientEntry("@ann/stocks", { slots: ["desktop.widget/v1"] }),
  ];
  const allClients = [...islandOnly, ...desktopPlugins];

  const monitorA = resolveNeededDesktopPlugins([{ widgetId: "world-clock-desktop" }], {
    builtinWidgetIds: BUILTINS,
    clients: allClients,
    dormant: [],
  });
  assert.deepEqual(
    selectDesktopClients(allClients, monitorA.activePlugins).map((entry) => entry.plugin),
    ["@fuyu/world-clock"],
  );

  const monitorB = resolveNeededDesktopPlugins([{ widgetId: "weather" }], {
    builtinWidgetIds: BUILTINS,
    clients: allClients,
    dormant: [],
  });
  assert.deepEqual(
    selectDesktopClients(allClients, monitorB.activePlugins).map((entry) => entry.plugin),
    ["@fuyu/weather"],
  );

  const monitorC = resolveNeededDesktopPlugins([{ widgetId: "custom-id", pluginId: "@ann/stocks" }], {
    builtinWidgetIds: BUILTINS,
    clients: allClients,
    dormant: [],
  });
  assert.deepEqual(
    selectDesktopClients(allClients, monitorC.activePlugins).map((entry) => entry.plugin),
    ["@ann/stocks"],
  );
});

test("desktop runtime prefers client.desktop over client.island and unloads fiber + WS when last widget instance is removed", async () => {
  const clients = [
    clientEntry("@ann/clock", { window: "island", slots: ["island.page/v1", "desktop.widget/v1"] }),
    clientEntry("@ann/clock", { window: "desktop", slots: ["desktop.widget/v1"] }),
    clientEntry("@ann/notes", { window: "island", slots: ["island.page/v1"] }),
  ];

  const registry = createSlots({ "desktop.widget/v1": {}, "island.page/v1": {} });
  let openedWs = 0;
  let closedWs = 0;
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async () => ({
      default: (ctx) => ctx.slots.add("desktop.widget/v1", { id: "clock-desk", component: () => null }),
    }),
    connectPlugin: () => {
      openedWs += 1;
      return {
        ready: Promise.resolve(true),
        close: () => {
          closedWs += 1;
        },
      };
    },
  });

  const beforeRemove = resolveNeededDesktopPlugins([{ widgetId: "clock-desk", pluginId: "@ann/clock" }], {
    builtinWidgetIds: BUILTINS,
    clients,
    dormant: [],
  });
  const selected = selectDesktopClients(clients, beforeRemove.activePlugins);
  assert.deepEqual(
    selected.map((entry) => entry.id),
    ["@ann/clock#desktop"],
  );
  await loader.sync(selected);
  assert.equal(registry.items("desktop.widget/v1").length, 1);
  assert.equal(openedWs, 1);
  assert.equal(closedWs, 0);

  const afterRemove = resolveNeededDesktopPlugins([], {
    builtinWidgetIds: BUILTINS,
    clients,
    dormant: [],
  });
  await loader.sync(selectDesktopClients(clients, afterRemove.activePlugins));
  assert.equal(registry.items("desktop.widget/v1").length, 0);
  assert.equal(openedWs, 1);
  assert.equal(closedWs, 1);
  await loader.stop();
});

test("placing a dormant desktop widget requests wake and dormantSlots helpers expose static desktop and settings metadata", async () => {
  const dormant = [
    dormantEntry("@ann/desk-clock", { windows: ["island"], slots: ["desktop.widget/v1", "settings.section/v1"], desktopWidgets: { defaultSize: "m" } }),
    dormantEntry("@ann/pure-island", { windows: ["island"], slots: ["island.page/v1"] }),
  ];
  updateDormantSlots(dormant);
  assert.deepEqual(
    dormantDesktopWidgets().map((entry) => entry.plugin),
    ["@ann/desk-clock"],
  );
  assert.deepEqual([...dormantSectionOwners()], ["@ann/desk-clock"]);

  const resolved = resolveNeededDesktopPlugins([{ widgetId: "@ann/desk-clock" }], {
    builtinWidgetIds: BUILTINS,
    clients: [],
    dormant,
  });
  assert.deepEqual([...resolved.wakePlugins], ["@ann/desk-clock"]);
  assert.deepEqual([...resolved.activePlugins], ["@ann/desk-clock"]);

  let wakeCalls = 0;
  let releaseWake;
  const dispose = registerClientWaker("desktop", () => {
    wakeCalls += 1;
    return new Promise((resolve) => {
      releaseWake = () => resolve(true);
    });
  });
  const first = wakePluginClient("@ann/desk-clock", "desktop");
  const second = wakePluginClient("@ann/desk-clock", "desktop");
  assert.equal(wakeCalls, 1);
  releaseWake();
  assert.deepEqual(await Promise.all([first, second]), [true, true]);
  dispose();
});

test("benchmark: 50 plugins across 2 desktop monitors drop per-screen client loads and WebSockets from 100 to 1", () => {
  const clients = [
    clientEntry("@fuyu/weather", { slots: ["island.page/v1", "island.widget/v1"], desktopWidgets: { defaultSize: "m" } }),
    ...Array.from({ length: 49 }, (_, index) =>
      clientEntry(`@ann/island-${index}`, { slots: ["island.page/v1", "settings.section/v1"] }),
    ),
  ];
  const legacyLoadsAcross2Monitors = clients.length * 2;
  const monitor1 = selectDesktopClients(
    clients,
    resolveNeededDesktopPlugins([{ widgetId: "weather" }], { builtinWidgetIds: BUILTINS, clients, dormant: [] }).activePlugins,
  );
  const monitor2 = selectDesktopClients(
    clients,
    resolveNeededDesktopPlugins([{ widgetId: "todos" }], { builtinWidgetIds: BUILTINS, clients, dormant: [] }).activePlugins,
  );
  assert.equal(legacyLoadsAcross2Monitors, 100);
  assert.equal(monitor1.length + monitor2.length, 1);
});
