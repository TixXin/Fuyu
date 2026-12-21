import assert from "node:assert/strict";
import { test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { SlotItems } from "@fuyu/plugin-base/client/react";
import { createSlots } from "@fuyu/plugin-base/client/slots";
import { externalSlotProps } from "../../../src/desktop/ui/features/plugin-kernel/externalSlotProps.ts";
import {
  declaredSlotPointsOfOwner,
  resetDeclaredSlotPointsForTests,
  slotPropsAllowlist,
  slotSurfaceOf,
  updateDeclaredSlotPoints,
  windowForSurface,
} from "../../../src/desktop/ui/features/plugin-kernel/slotPointsRegistry.ts";
import {
  dormantDesktopWidgets,
  dormantSlotsForSurface,
  resetDormantSlotsForTests,
  updateDormantSlots,
} from "../../../src/desktop/ui/features/plugin-kernel/dormantSlots.ts";
import {
  isDesktopCapableClient,
  isDesktopCapableDormant,
} from "../../../src/desktop/ui/features/plugin-kernel/desktopRuntimeFilter.ts";
import { resolvePluginWindowView } from "../../../src/desktop/ui/windows/plugin-window/resolvePluginWindowView.ts";

test("slotPointsRegistry resolves built-in and dynamic slot surfaces and props allowlists without prefix guessing", () => {
  resetDeclaredSlotPointsForTests();
  assert.equal(slotSurfaceOf("side-dock.action/v1"), "side-dock");
  assert.equal(windowForSurface("side-dock"), "island");
  assert.equal(slotSurfaceOf("desktop.widget/v1"), "desktop");
  assert.equal(slotSurfaceOf("plugin-window.view/v1"), "plugin-window");

  const pluginWindowRegistry = createSlots({});
  updateDeclaredSlotPoints(
    {
      "alice.notes/v1": {
        surface: "plugin-window",
        owner: "@alice/notes-base",
        active: true,
        kind: "list",
        perPlugin: 4,
        props: ["noteId", "width"],
      },
      "alice.desk-cards/v1": {
        surface: "desktop",
        owner: "@alice/desk-base",
        active: true,
        kind: "list",
        perPlugin: 6,
        props: ["instanceId", "size"],
      },
    },
    { "plugin-window": pluginWindowRegistry },
  );

  assert.equal(slotSurfaceOf("alice.notes/v1"), "plugin-window");
  assert.equal(slotSurfaceOf("alice.desk-cards/v1"), "desktop");
  assert.deepEqual(declaredSlotPointsOfOwner("@alice/notes-base", "plugin-window"), ["alice.notes/v1"]);
  assert.deepEqual(slotPropsAllowlist("alice.notes/v1", pluginWindowRegistry), ["noteId", "width"]);

  const filtered = externalSlotProps(
    "alice.notes/v1",
    { noteId: "n-42", width: 300, secretHostCallback: () => {}, internalState: "hidden" },
    pluginWindowRegistry,
  );
  assert.deepEqual(filtered, { noteId: "n-42", width: 300 });

  resetDeclaredSlotPointsForTests();
});

test("dormantSlots and desktopRuntimeFilter match custom surface slotPoints generically without hardcoding desktop.widget/v1", () => {
  resetDeclaredSlotPointsForTests();
  resetDormantSlotsForTests();

  updateDeclaredSlotPoints({
    "alice.desk-cards/v1": {
      surface: "desktop",
      owner: "@alice/desk-base",
      active: true,
      kind: "list",
      perPlugin: 4,
      props: ["size"],
    },
    "alice.hud/v1": {
      surface: "plugin-window",
      owner: "@alice/hud-base",
      active: true,
      kind: "list",
      perPlugin: 2,
      props: ["windowId"],
    },
  });

  const dormantList = [
    { plugin: "@bob/desk-contrib", displayName: null, icon: null, windows: ["island"], slots: ["alice.desk-cards/v1"] },
    { plugin: "@carol/hud-contrib", displayName: null, icon: null, windows: [], slots: ["alice.hud/v1"] },
  ];
  updateDormantSlots(dormantList);

  assert.deepEqual(dormantDesktopWidgets().map((e) => e.plugin), ["@bob/desk-contrib"]);
  assert.deepEqual(dormantSlotsForSurface("plugin-window").map((e) => e.plugin), ["@carol/hud-contrib"]);
  assert.equal(isDesktopCapableDormant(dormantList[0]), true);
  assert.equal(isDesktopCapableDormant(dormantList[1]), false);
  assert.equal(
    isDesktopCapableClient({
      id: "@bob/desk-contrib#island",
      plugin: "@bob/desk-contrib",
      window: "island",
      path: "island.js",
      version: "1",
      slots: ["alice.desk-cards/v1"],
    }),
    true,
  );

  resetDormantSlotsForTests();
  resetDeclaredSlotPointsForTests();
});

test("resolvePluginWindowView renders third-party contributions for slotPoints host windows while strictly filtering non-host windows by owner", () => {
  resetDeclaredSlotPointsForTests();
  const registry = createSlots({
    "plugin-window.view/v1": { surface: "plugin-window", kind: "list", perPlugin: 8, keyByOwner: true, props: ["windowId", "kind", "title"] },
  });

  registry.add(
    "plugin-window.view/v1",
    { id: "main", windowId: "main", title: "Plain Main", component: () => createElement("div", null, "plain-own") },
    "@plain/app",
    { external: true },
  );
  registry.add(
    "plugin-window.view/v1",
    { id: "main", windowId: "main", title: "Spoofed", component: () => createElement("div", null, "spoofed") },
    "@evil/spoof",
    { external: true },
  );

  updateDeclaredSlotPoints(
    {
      "alice.cards/v1": {
        surface: "plugin-window",
        owner: "@alice/deck",
        active: true,
        kind: "list",
        perPlugin: 4,
        props: ["windowId", "title"],
      },
      "mallory.other/v1": {
        surface: "plugin-window",
        owner: "@mallory/host",
        active: true,
        kind: "list",
        perPlugin: 4,
        props: ["windowId"],
      },
    },
    { "plugin-window": registry },
  );

  let receivedContributorProps = null;
  registry.add(
    "alice.cards/v1",
    {
      id: "bob-widget",
      component: (props) => {
        receivedContributorProps = props;
        return createElement("section", { "data-contrib": "bob" }, `${props.windowId}:${props.title}`);
      },
    },
    "@bob/widget",
    { external: true },
  );
  registry.add(
    "mallory.other/v1",
    { id: "mallory-item", component: () => createElement("div", null, "wrong-host") },
    "@mallory/contrib",
    { external: true },
  );

  const viewEntries = registry.items("plugin-window.view/v1");

  const nonHostResolved = resolvePluginWindowView({
    plugin: "@plain/app",
    windowId: "main",
    viewEntries,
    registry,
  });
  assert.equal(nonHostResolved.mode, "own-view");
  assert.equal(nonHostResolved.ownEntry?.owner, "@plain/app");
  assert.deepEqual(nonHostResolved.hostedSlots, []);

  const spoofAttempt = resolvePluginWindowView({
    plugin: "@victim/no-view",
    windowId: "main",
    slot: "alice.cards/v1",
    viewEntries,
    registry,
  });
  assert.equal(spoofAttempt.mode, "empty");
  assert.equal(spoofAttempt.ownEntry, undefined);
  assert.deepEqual(spoofAttempt.hostedSlots, []);

  const hostResolved = resolvePluginWindowView({
    plugin: "@alice/deck",
    windowId: "deck-win",
    viewEntries,
    registry,
  });
  assert.equal(hostResolved.mode, "hosted-slots");
  assert.deepEqual(hostResolved.hostedSlots, ["alice.cards/v1"]);

  const rawWindowProps = { windowId: "deck-win", kind: "overlay", title: "Deck", internalSecret: "blocked" };
  const html = renderToStaticMarkup(
    createElement(SlotItems, {
      registry,
      name: hostResolved.hostedSlots[0],
      props: rawWindowProps,
      propsFor: (item, p) => (item.external ? externalSlotProps(hostResolved.hostedSlots[0], p, registry) : p),
      wrap: (item, node) => createElement("div", { className: "plugin-slot", "data-slot": hostResolved.hostedSlots[0], "data-plugin": item.owner }, node),
    }),
  );
  assert.match(html, /data-slot="alice\.cards\/v1"/);
  assert.match(html, /data-plugin="@bob\/widget"/);
  assert.match(html, /<section data-contrib="bob">deck-win:Deck<\/section>/);
  assert.doesNotMatch(html, /wrong-host/);
  assert.deepEqual(receivedContributorProps, { windowId: "deck-win", title: "Deck" });

  updateDeclaredSlotPoints({}, { "plugin-window": registry });
  assert.deepEqual(registry.items("alice.cards/v1"), []);

  resetDeclaredSlotPointsForTests();
});

test("hosted dynamic slot isolates a crashing third-party contributor via ItemBoundary while keeping sibling contributors alive", () => {
  resetDeclaredSlotPointsForTests();
  const registry = createSlots({});
  updateDeclaredSlotPoints(
    {
      "alice.cards/v1": {
        surface: "plugin-window",
        owner: "@alice/deck",
        active: true,
        kind: "list",
        perPlugin: 4,
        props: ["windowId"],
      },
    },
    { "plugin-window": registry },
  );

  registry.add(
    "alice.cards/v1",
    { id: "ok", order: 1, component: ({ windowId }) => createElement("p", null, `ok:${windowId}`) },
    "@bob/ok",
    { external: true },
  );
  registry.add(
    "alice.cards/v1",
    {
      id: "crash",
      order: 2,
      component: () => {
        throw new Error("bad contributor");
      },
    },
    "@mallory/crash",
    { external: true },
  );

  let elements = [];
  const Probe = () => {
    elements = SlotItems({
      registry,
      name: "alice.cards/v1",
      props: { windowId: "w1", secret: "no" },
      propsFor: (item, p) => (item.external ? externalSlotProps("alice.cards/v1", p, registry) : p),
    });
    return null;
  };
  renderToStaticMarkup(createElement(Probe));
  assert.equal(elements.length, 2);
  assert.equal(renderToStaticMarkup(elements[0]), "<p>ok:w1</p>");

  const failures = [];
  const badBoundary = elements[1];
  const instance = new badBoundary.type({ ...badBoundary.props, onError: (f) => failures.push(f) });
  const err = new Error("bad contributor");
  instance.state = badBoundary.type.getDerivedStateFromError(err);
  instance.componentDidCatch(err);
  assert.equal(instance.render(), null);
  assert.equal(failures.length, 1);
  assert.equal(failures[0].owner, "@mallory/crash");

  resetDeclaredSlotPointsForTests();
});
