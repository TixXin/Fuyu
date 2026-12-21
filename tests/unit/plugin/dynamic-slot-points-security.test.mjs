import assert from "node:assert/strict";
import { test } from "node:test";
import { BUILTIN, createSlots, SlotError } from "@fuyu/plugin-base/client/slots";
import {
  builtinRulesForWindow,
  resetDeclaredSlotPointsForTests,
  selectWindowClients,
  updateDeclaredSlotPoints,
} from "../../../src/desktop/ui/features/plugin-kernel/slotPointsRegistry.ts";
import {
  collectDormantPlaceholderTargets,
  resetDormantSlotsForTests,
} from "../../../src/desktop/ui/features/plugin-kernel/dormantSlots.ts";
import { selectPluginWindowClients } from "../../../src/desktop/ui/windows/plugin-window/resolvePluginWindowView.ts";

const View = () => null;

test("S1: updateDeclaredSlotPoints refuses host-scope or built-in slot takeover and preserves classic, builtinOnly, and keyByOwner", () => {
  resetDeclaredSlotPointsForTests();
  const settingsRegistry = createSlots(builtinRulesForWindow("settings"));
  const islandRegistry = createSlots(builtinRulesForWindow("island"));
  const pluginWinRegistry = createSlots(builtinRulesForWindow("plugin-window"));

  settingsRegistry.add("settings.layout/v1", { id: "classic", component: View });

  updateDeclaredSlotPoints(
    {
      "settings.layout/v1": { surface: "settings", owner: "@settings/x", active: true, kind: "list", perPlugin: 4, props: [] },
      "island.alert/v1": { surface: "island", owner: "@island/x", active: true, kind: "list", perPlugin: 4, props: [] },
      "plugin-window.view/v1": { surface: "plugin-window", owner: "@plugin-window/x", active: true, kind: "list", perPlugin: 4, props: [] },
      "island.future/v1": { surface: "island", owner: "@island/x", active: true, kind: "list", perPlugin: 4, props: [] },
    },
    { settings: settingsRegistry, island: islandRegistry, "plugin-window": pluginWinRegistry },
  );

  assert.equal(settingsRegistry.rule("settings.layout/v1")?.owner, undefined);
  assert.deepEqual(settingsRegistry.rule("settings.layout/v1")?.protectedIds, ["classic"]);
  assert.throws(
    () => settingsRegistry.add("settings.layout/v1", { id: "classic", component: View }, "@settings/x", { external: true, experimental: ["settings.layout/v1"] }),
    (err) => err instanceof SlotError && err.code === "forbidden",
  );
  assert.equal(islandRegistry.rule("island.alert/v1")?.builtinOnly, true);
  assert.equal(islandRegistry.rule("island.future/v1"), undefined);
  assert.equal(pluginWinRegistry.rule("plugin-window.view/v1")?.keyByOwner, true);

  updateDeclaredSlotPoints({}, { settings: settingsRegistry, island: islandRegistry, "plugin-window": pluginWinRegistry });
  assert.equal(settingsRegistry.items("settings.layout/v1").length, 1);
  assert.equal(settingsRegistry.items("settings.layout/v1")[0].owner, BUILTIN);
  assert.equal(pluginWinRegistry.rule("plugin-window.view/v1")?.keyByOwner, true);

  resetDeclaredSlotPointsForTests();
});

test("M6: plugin-window only loads plugin-window clients belonging to that window and never loads island/settings/other-window clients", () => {
  resetDeclaredSlotPointsForTests();
  const registry = createSlots(builtinRulesForWindow("plugin-window"));
  updateDeclaredSlotPoints(
    {
      "alice.cards/v1": { surface: "plugin-window", owner: "@alice/deck", active: true, kind: "list", perPlugin: 4, props: ["windowId"] },
    },
    { "plugin-window": registry },
  );

  const allClients = [
    { id: "@alice/deck#plugin-window", plugin: "@alice/deck", window: "plugin-window", path: "alice/win.js", version: "1", slots: ["plugin-window.view/v1"] },
    { id: "@alice/deck#island", plugin: "@alice/deck", window: "island", path: "alice/island.js", version: "1", slots: ["island.page/v1"] },
    { id: "@bob/card#plugin-window", plugin: "@bob/card", window: "plugin-window", path: "bob/win.js", version: "1", slots: ["alice.cards/v1"] },
    { id: "@carol/wrong-win#island", plugin: "@carol/wrong-win", window: "island", path: "carol/island.js", version: "1", slots: ["alice.cards/v1"] },
    { id: "@carol/wrong-win#settings", plugin: "@carol/wrong-win", window: "settings", path: "carol/settings.js", version: "1", slots: ["alice.cards/v1"] },
    { id: "@other/unrelated#plugin-window", plugin: "@other/unrelated", window: "plugin-window", path: "other/win.js", version: "1", slots: ["plugin-window.view/v1"] },
  ];

  assert.deepEqual(
    selectWindowClients(allClients, "plugin-window", registry).map((c) => c.id),
    ["@alice/deck#plugin-window", "@bob/card#plugin-window", "@other/unrelated#plugin-window"],
  );

  assert.deepEqual(
    selectPluginWindowClients(allClients, { plugin: "@alice/deck", registry }).map((c) => c.id),
    ["@alice/deck#plugin-window", "@bob/card#plugin-window"],
  );

  assert.deepEqual(
    selectPluginWindowClients(allClients, { plugin: "@other/unrelated", registry }).map((c) => c.id),
    ["@other/unrelated#plugin-window"],
  );

  resetDeclaredSlotPointsForTests();
});

test("L1, L2 & L7: dormant placeholders skip island.widget/v1 and cross-window entries, desktop rules keep side-dock.action/v1, and stale syncedCleanup heals", () => {
  resetDeclaredSlotPointsForTests();
  resetDormantSlotsForTests();

  const desktopRules = builtinRulesForWindow("desktop");
  assert.equal(Object.hasOwn(desktopRules, "side-dock.action/v1"), true);

  const islandRegistry = createSlots(builtinRulesForWindow("island"));
  const targets = collectDormantPlaceholderTargets(
    [
      { plugin: "@fuyu/weather", displayName: null, icon: null, windows: ["island"], slots: ["island.widget/v1", "desktop.widget/v1"] },
      { plugin: "@fuyu/pomodoro", displayName: null, icon: null, windows: ["island"], slots: ["island.page/v1", "island.widget/v1"] },
    ],
    islandRegistry,
    { surfaces: ["island", "side-dock"], targetWindow: "island" },
  );
  assert.deepEqual(
    targets.map((t) => `${t.entry.plugin}:${t.slot}`),
    ["@fuyu/pomodoro:island.page/v1"],
  );

  const pluginWinRegistry = createSlots(builtinRulesForWindow("plugin-window"));
  updateDeclaredSlotPoints(
    {
      "alice.cards/v1": { surface: "plugin-window", owner: "@alice/deck", active: true, kind: "list", perPlugin: 4, props: [] },
    },
    { "plugin-window": pluginWinRegistry },
  );
  const pwTargets = collectDormantPlaceholderTargets(
    [
      { plugin: "@carol/island-only", displayName: null, icon: null, windows: ["island"], slots: ["alice.cards/v1"] },
      { plugin: "@dave/own-win", displayName: null, icon: null, windows: ["plugin-window"], slots: ["plugin-window.view/v1"] },
      { plugin: "@erin/card", displayName: null, icon: null, windows: ["plugin-window"], slots: ["alice.cards/v1"] },
    ],
    pluginWinRegistry,
    { surfaces: ["plugin-window"], targetWindow: "plugin-window" },
  );
  assert.deepEqual(
    pwTargets.map((t) => `${t.entry.plugin}:${t.slot}`),
    ["@erin/card:alice.cards/v1"],
  );

  pluginWinRegistry.undefine("alice.cards/v1", "@alice/deck");
  assert.equal(pluginWinRegistry.rule("alice.cards/v1"), undefined);
  updateDeclaredSlotPoints(
    {
      "alice.cards/v1": { surface: "plugin-window", owner: "@alice/deck", active: true, kind: "list", perPlugin: 4, props: [] },
    },
    { "plugin-window": pluginWinRegistry },
  );
  assert.equal(pluginWinRegistry.rule("alice.cards/v1")?.owner, "@alice/deck");

  resetDormantSlotsForTests();
  resetDeclaredSlotPointsForTests();
});
