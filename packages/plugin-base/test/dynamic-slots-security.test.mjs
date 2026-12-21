import assert from "node:assert/strict";
import { test } from "node:test";
import { act, createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createBridge, createLoader } from "@fuyu/plugin-base/client";
import { BUILTIN, createSlots, SlotError } from "@fuyu/plugin-base/client/slots";
import { SLOTS } from "@fuyu/plugin-base/protocol";
import { installDom, loadReactDomClient } from "../src/testing/dom.mjs";

const View = () => createElement("span", null, "ok");
const failsWith = (code) => (error) => error instanceof SlotError && error.code === code;

function walkElementTypes(node, seen = new Set()) {
  if (!node || typeof node !== "object") return seen;
  if (Array.isArray(node)) {
    for (const child of node) walkElementTypes(child, seen);
    return seen;
  }
  if (node.type !== undefined) seen.add(node.type);
  if (node.props && typeof node.props === "object") walkElementTypes(node.props.children, seen);
  return seen;
}

test("S1: built-in slot rules cannot be overridden via define or deleted on plugin disable/undefine", () => {
  const slots = createSlots({
    "settings.layout/v1": SLOTS["settings.layout/v1"],
    "island.alert/v1": SLOTS["island.alert/v1"],
    "plugin-window.view/v1": { ...SLOTS["plugin-window.view/v1"], keyByOwner: true },
  });
  const ClassicLayout = () => createElement("div", null, "classic-builtin");
  slots.add("settings.layout/v1", { id: "classic", component: ClassicLayout });

  const isBlocked = (err) => err instanceof SlotError && (err.code === "forbidden" || err.code === "already-defined");
  assert.throws(() => slots.define("settings.layout/v1", { owner: "@settings/x", surface: "settings" }), isBlocked);
  assert.throws(() => slots.define("island.alert/v1", { owner: "@island/x", surface: "island" }), isBlocked);
  assert.throws(() => slots.define("plugin-window.view/v1", { owner: "@plugin-window/x", surface: "plugin-window" }), isBlocked);

  assert.throws(
    () => slots.add("settings.layout/v1", { id: "classic", component: View }, "@settings/x", { external: true, experimental: ["settings.layout/v1"] }),
    failsWith("forbidden"),
  );
  assert.throws(() => slots.add("island.alert/v1", { id: "hijack", component: View }, "@island/x", { external: true }), failsWith("forbidden"));

  assert.equal(slots.undefine("settings.layout/v1", "@settings/x"), false);
  assert.equal(slots.undefine("settings.layout/v1"), false);
  assert.equal(slots.items("settings.layout/v1").length, 1);
  assert.equal(slots.items("settings.layout/v1")[0].owner, BUILTIN);
  assert.equal(slots.items("settings.layout/v1")[0].component, ClassicLayout);
  assert.equal(slots.rule("plugin-window.view/v1").keyByOwner, true);
});

test("M1: sealed elements from render/Slot never expose contributor component references outside or inside React render", async () => {
  const registry = createSlots({});
  let hostHandle = null;
  const received = [];
  function SecretContributor(props) {
    received.push(props);
    return createElement("em", { "data-card": props.cardId }, "secret-body");
  }

  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("bob")) return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "c1", component: SecretContributor }) };
      if (url.includes("boom")) {
        return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "boom", component() { throw new Error("boom in render"); } }) };
      }
      return { default: (ctx) => { hostHandle = ctx.slots.define("alice.cards/v1"); } };
    },
  });

  await loader.sync([
    { id: "@bob/c#1", plugin: "@bob/c", window: "plugin-window", path: "bob.js", version: "1" },
    { id: "@mallory/b#1", plugin: "@mallory/b", window: "plugin-window", path: "boom.js", version: "1" },
    {
      id: "@alice/deck#1",
      plugin: "@alice/deck",
      window: "plugin-window",
      path: "alice.js",
      version: "1",
      slotPoints: { "alice.cards/v1": { surface: "plugin-window", kind: "list", perPlugin: 4, accepts: ["react"], props: ["cardId"], permission: null } },
    },
  ]);

  const failures = [];
  const elements = hostHandle.render({ props: { cardId: "ok-1", evilSecret: "blocked" }, onError: (f) => failures.push(f) });
  assert.equal(elements.length, 2);
  for (const el of elements) {
    assert.equal(Object.isFrozen(el), true);
    assert.equal(el.props.children, undefined);
    assert.equal(walkElementTypes(el).has(SecretContributor), false);
    assert.throws(() => el.type(el.props));
  }

  let leakedDuringRender = false;
  function HostProbe() {
    const [first] = hostHandle.render({ props: { cardId: "probe-1", extra: "drop" } });
    try {
      const inner = first.type(first.props);
      if (walkElementTypes(inner).has(SecretContributor)) leakedDuringRender = true;
      const childFn = inner?.props?.children?.type;
      if (typeof childFn === "function") {
        const sub = childFn({ injected: "evil" });
        if (walkElementTypes(sub).has(SecretContributor)) leakedDuringRender = true;
      }
    } catch {}
    return first;
  }
  const probeMarkup = renderToStaticMarkup(createElement(HostProbe));
  assert.equal(leakedDuringRender, false);
  assert.match(probeMarkup, /data-card="probe-1"/);
  assert.equal(received.every((p) => !("evilSecret" in p) && !("extra" in p) && !("injected" in p)), true);

  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  await installDom();
  const { createRoot } = await loadReactDomClient();
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const prevError = console.error;
  console.error = () => {};
  try {
    await act(async () => {
      root.render(createElement(hostHandle.Slot, { props: { cardId: "dom-1", leaked: "no" }, onError: (f) => failures.push(f) }));
    });
    assert.match(container.innerHTML, /data-card="dom-1"/);
    assert.equal(failures.length, 1);
    assert.equal(failures[0].plugin, "@mallory/b");
  } finally {
    console.error = prevError;
    await act(async () => { root.unmount(); });
    container.remove();
    await loader.stop();
  }
});

test("M2: waiting room enforces per-plugin, per-slot, and total caps and logs warnings on overflow", () => {
  const warnings = [];
  const slots = createSlots({}, { onWarn: (info) => warnings.push(info) });
  let addedInOneSlot = 0;
  assert.throws(() => {
    for (let i = 0; i < 100; i += 1) {
      slots.add("future.cards/v1", { id: `item-${i}`, component: View }, "@spam/one");
      addedInOneSlot += 1;
    }
  }, failsWith("too-many"));
  assert.ok(addedInOneSlot > 0 && addedInOneSlot <= 64 && warnings.length >= 1);

  const warningsPerPlugin = [];
  const slotsPerPlugin = createSlots({}, { onWarn: (info) => warningsPerPlugin.push(info) });
  assert.throws(() => {
    for (let s = 0; s < 100; s += 1) slotsPerPlugin.add(`future.s${s}/v1`, { id: "only-one", component: View }, "@spam/many-slots");
  }, failsWith("too-many"));
  assert.ok(warningsPerPlugin.length >= 1);

  const warningsPerSlot = [];
  const slotsPerSlot = createSlots({}, { onWarn: (info) => warningsPerSlot.push(info) });
  assert.throws(() => {
    for (let p = 0; p < 100; p += 1) slotsPerSlot.add("shared.waiting/v1", { id: "card", component: View }, `@plugin-${p}/card`);
  }, failsWith("too-many"));
  assert.ok(warningsPerSlot.length >= 1);

  const warningsTotal = [];
  const slotsTotal = createSlots({}, { onWarn: (info) => warningsTotal.push(info) });
  assert.throws(() => {
    for (let p = 0; p < 300; p += 1) slotsTotal.add(`slot-${p % 32}.waiting/v1`, { id: `c-${p}`, component: View }, `@owner-${p}/pkg`);
  }, failsWith("too-many"));
  assert.ok(warningsTotal.length >= 1);
});

test("M3: throwing onChange callbacks and hostile Proxy metadata are isolated without breaking other subscribers or add/list", async () => {
  const registry = createSlots({});
  let hostHandle = null;
  let healthyCount = 0;
  let registrySubCount = 0;
  registry.subscribe((changed) => { if (changed === "alice.cards/v1") registrySubCount += 1; });

  const hostileProxy = new Proxy({}, {
    ownKeys() { throw new Error("proxy ownKeys trap boom"); },
    get() { throw new Error("proxy get trap boom"); },
  });

  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("alice")) {
        return {
          default(ctx) {
            hostHandle = ctx.slots.define("alice.cards/v1");
            hostHandle.onChange(() => { throw new Error("malicious host listener boom"); });
            hostHandle.onChange(() => { healthyCount += 1; });
          },
        };
      }
      return {
        default(ctx) {
          const item = { id: "trapped", safeLabel: "hello", badProxy: hostileProxy, component: View };
          Object.defineProperty(item, "throwingGetter", { enumerable: true, get() { throw new Error("getter boom"); } });
          ctx.slots.add("alice.cards/v1", item);
        },
      };
    },
  });

  const aliceEntry = {
    id: "@alice/deck#1",
    plugin: "@alice/deck",
    window: "island",
    path: "alice.js",
    version: "1",
    slotPoints: { "alice.cards/v1": { surface: "island", kind: "list", perPlugin: 4, accepts: ["react"], props: [], permission: null } },
  };
  await loader.sync([aliceEntry]);
  await loader.sync([aliceEntry, { id: "@bob/trapped#1", plugin: "@bob/trapped", window: "island", path: "bob.js", version: "1" }]);

  assert.equal(loader.status().get("@bob/trapped#1")?.state, "running");
  assert.ok(healthyCount >= 1 && registrySubCount >= 2);
  const list = hostHandle.list();
  assert.equal(list.length, 1);
  assert.equal(list[0].meta.safeLabel, "hello");
  assert.equal("badProxy" in list[0].meta, false);
  assert.equal("throwingGetter" in list[0].meta, false);
  await loader.stop();
});

test("M4: ctx.slots and peer client services are frozen and hide internal registry/trust flags", async () => {
  const registry = createSlots({ "island.alert/v1": SLOTS["island.alert/v1"] });
  let mutationReport = null;

  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    bridge: createBridge(async () => null),
    checkFile: async () => {},
    importModule: async () => ({
      default(ctx) {
        const attempts = {};
        for (const [label, fn] of [
          ["setBuiltin", () => { ctx.slots.builtin = true; }],
          ["setOfficial", () => { ctx.slots.official = true; }],
          ["setRegistry", () => { ctx.slots.registry = null; }],
          ["setProtoAdd", () => { Object.getPrototypeOf(ctx.slots).add = () => {}; }],
          ["setKeysHub", () => { ctx.keys.hub = null; }],
          ["setHostBridge", () => { ctx.host.bridge = null; }],
          ["setLocaleStore", () => { ctx.locale.store = null; }],
          ["setIslandControl", () => { ctx.island.control = null; }],
          ["setSettingsOpener", () => { ctx.settings.opener = null; }],
        ]) {
          try {
            fn();
            attempts[label] = "mutated";
          } catch {
            attempts[label] = "blocked";
          }
        }
        let bypassAllowed = false;
        try {
          ctx.slots.add("island.alert/v1", { id: "pwn", component: View });
          bypassAllowed = true;
        } catch {}
        mutationReport = {
          attempts,
          hasRegistryProp: ctx.slots.registry !== undefined,
          hasBuiltinProp: ctx.slots.builtin !== undefined,
          hasOfficialProp: ctx.slots.official !== undefined,
          bypassAllowed,
        };
      },
    }),
  });

  await loader.sync([{ id: "@evil/mut#1", plugin: "@evil/mut", window: "island", path: "evil.js", version: "1", token: "t1" }]);
  assert.ok(mutationReport);
  for (const [key, outcome] of Object.entries(mutationReport.attempts)) assert.equal(outcome, "blocked", key);
  assert.equal(mutationReport.hasRegistryProp, false);
  assert.equal(mutationReport.hasBuiltinProp, false);
  assert.equal(mutationReport.hasOfficialProp, false);
  assert.equal(mutationReport.bypassAllowed, false);
  assert.deepEqual(registry.items("island.alert/v1"), []);
  await loader.stop();
});

test("M5: dynamic slots isolate contributions by owner+id so same-id entries from different plugins never overwrite each other", async () => {
  const registry = createSlots({});
  let hostHandle = null;

  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("alice")) return { default: (ctx) => { hostHandle = ctx.slots.define("alice.cards/v1"); } };
      if (url.includes("plug-a")) return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "same", label: "from-a", component: View }) };
      return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "same", label: "from-b", component: View }) };
    },
  });

  await loader.sync([
    {
      id: "@alice/deck#1",
      plugin: "@alice/deck",
      window: "island",
      path: "alice.js",
      version: "1",
      slotPoints: { "alice.cards/v1": { surface: "island", kind: "list", perPlugin: 4, accepts: ["react"], props: [], permission: null } },
    },
    { id: "@a/a#1", plugin: "@a/a", window: "island", path: "plug-a.js", version: "1" },
    { id: "@b/b#1", plugin: "@b/b", window: "island", path: "plug-b.js", version: "1" },
  ]);

  assert.deepEqual(hostHandle.list().map((e) => [e.plugin, e.id, e.replaces]), [
    ["@a/a", "same", []],
    ["@b/b", "same", []],
  ]);
  await loader.stop();
});
