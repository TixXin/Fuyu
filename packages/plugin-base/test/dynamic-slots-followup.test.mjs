import assert from "node:assert/strict";
import { test } from "node:test";
import { act, createElement, useEffect, useState } from "react";
import { createLoader } from "@fuyu/plugin-base/client";
import { createSlots, MAX_WAITING_PER_PLUGIN, SlotError } from "@fuyu/plugin-base/client/slots";
import { SLOTS } from "@fuyu/plugin-base/protocol";
import { installDom, loadReactDomClient } from "../src/testing/dom.mjs";

const View = () => createElement("span", null, "ok");
const failsWith = (code) => (error) => error instanceof SlotError && error.code === code;
const ORIGINAL = Symbol.for("cordis.original");
const ownerIds = (slots, name) => slots.items(name).map((item) => `${item.owner}:${item.id}`).sort();
const ALICE_POINT = { "alice.cards/v1": { surface: "island", kind: "list", perPlugin: 4, accepts: ["view", "react"], props: ["cardId"], permission: null } };

test("one plugin filling its waiting quota cannot block other plugins from waiting", () => {
  const warnings = [];
  const slots = createSlots({}, { onWarn: (info) => warnings.push(info) });
  let added = 0;
  assert.throws(() => {
    for (let s = 0; s < 200; s += 1) {
      slots.add(`future.s${s}/v1`, { id: "one", component: View }, "@spam/many");
      added += 1;
    }
  }, failsWith("too-many"));
  assert.ok(added <= MAX_WAITING_PER_PLUGIN);
  assert.ok(warnings.some((info) => info.code === "waiting-limit" && info.owner === "@spam/many"));
  assert.doesNotThrow(() => slots.add("alice.cards/v1", { id: "card", component: View }, "@bob/card"));
  assert.doesNotThrow(() => slots.add("future.s0/v1", { id: "card", component: View }, "@bob/card"));
});

test("many plugins can wait on the same slot name without a shared per-slot cap", () => {
  const slots = createSlots({});
  for (let p = 0; p < 100; p += 1) slots.add("shared.waiting/v1", { id: "card", component: View }, `@plugin-${p}/card`);
  slots.define("shared.waiting/v1", { owner: "@shared/host", surface: "island", perPlugin: 1 });
  assert.equal(slots.items("shared.waiting/v1").length, 100);
});

test("the total waiting cap is a fallback and one plugin may only take its share of it", () => {
  const warnings = [];
  const slots = createSlots({}, { maxWaitingTotal: 8, maxWaitingShare: 0.25, onWarn: (info) => warnings.push(info) });
  slots.add("future.a/v1", { id: "1", component: View }, "@a/a");
  slots.add("future.b/v1", { id: "2", component: View }, "@a/a");
  assert.throws(() => slots.add("future.c/v1", { id: "3", component: View }, "@a/a"), failsWith("too-many"));
  for (const owner of ["@b/b", "@c/c", "@d/d"]) {
    slots.add("future.a/v1", { id: "1", component: View }, owner);
    slots.add("future.a/v1", { id: "2", component: View }, owner);
  }
  assert.throws(() => slots.add("future.a/v1", { id: "1", component: View }, "@e/e"), failsWith("too-many"));
  assert.ok(warnings.filter((info) => info.code === "waiting-limit").length >= 2);
});

test("one plugin may only wait on a bounded number of distinct slot names", () => {
  const slots = createSlots({}, { maxWaitingSlotsPerPlugin: 3 });
  for (const name of ["future.a/v1", "future.b/v1", "future.c/v1"]) slots.add(name, { id: "1", component: View }, "@a/a");
  assert.throws(() => slots.add("future.d/v1", { id: "1", component: View }, "@a/a"), failsWith("too-many"));
  assert.doesNotThrow(() => slots.add("future.a/v1", { id: "2", component: View }, "@a/a"));
  assert.doesNotThrow(() => slots.add("future.d/v1", { id: "1", component: View }, "@b/b"));
});

test("an item whose getters start throwing later cannot break the owner's define or block other items", () => {
  let idReads = 0;
  const poison = new Proxy({ id: "poison", component: View }, {
    get(target, prop, receiver) {
      if (prop === "id" && ++idReads > 3) throw new Error("poison-id");
      return Reflect.get(target, prop, receiver);
    },
  });
  const slots = createSlots({}, { onWarn: () => {} });
  slots.add("alice.cards/v1", poison, "@evil/p");
  slots.add("alice.cards/v1", { id: "good", component: View }, "@good/g");
  let undefine = null;
  assert.doesNotThrow(() => { undefine = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island" }); });
  assert.equal(typeof undefine, "function");
  assert.deepEqual(ownerIds(slots, "alice.cards/v1"), ["@evil/p:poison", "@good/g:good"]);
});

test("an entry the owner's rule rejects is dropped from the waiting room, logged and reported to its contributor", () => {
  const warnings = [];
  const rejected = [];
  const slots = createSlots({}, { onWarn: (info) => warnings.push(info) });
  slots.add("alice.cards/v1", { id: "react-only", component: View }, "@bob/c", { onReject: (error, info) => rejected.push([error.code, info.dropped]) });
  slots.add("alice.cards/v1", { id: "view", view: { kind: "text", title: "hi" } }, "@carol/c");
  const undefine = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island", accepts: ["view"] });
  assert.deepEqual(ownerIds(slots, "alice.cards/v1"), ["@carol/c:view"]);
  assert.deepEqual(rejected, [["forbidden", true]]);
  assert.ok(warnings.some((info) => info.code === "forbidden" && info.owner === "@bob/c"));
  undefine();
  slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island", accepts: ["view", "react"] });
  assert.deepEqual(ownerIds(slots, "alice.cards/v1"), ["@carol/c:view"]);
});

test("disposing a newer same-owner definition restores the older one instead of deleting the slot", () => {
  const slots = createSlots({});
  const shell = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island" });
  const handle = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island", perPlugin: 2 });
  slots.add("alice.cards/v1", { id: "x", component: View }, "@bob/c");
  assert.equal(slots.rule("alice.cards/v1").perPlugin, 2);
  handle();
  assert.equal(slots.rule("alice.cards/v1")?.owner, "@alice/deck");
  assert.equal(slots.rule("alice.cards/v1").perPlugin, 4);
  assert.deepEqual(ownerIds(slots, "alice.cards/v1"), ["@bob/c:x"]);
  shell();
  assert.equal(slots.rule("alice.cards/v1"), undefined);

  const older = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island" });
  const newer = slots.define("alice.cards/v1", { owner: "@alice/deck", surface: "island", perPlugin: 3 });
  older();
  assert.equal(slots.rule("alice.cards/v1").perPlugin, 3);
  newer();
  assert.equal(slots.rule("alice.cards/v1"), undefined);
});

test("an official legacy overlay keeps the built-in props allowlist and meta when it declares none", () => {
  const base = { ...SLOTS["desktop.widget/v1"], props: ["width", "height"] };
  const slots = createSlots({ "desktop.widget/v1": base });
  slots.define("desktop.widget/v1", { owner: "@fuyu/base-desktop-widgets", official: true, surface: "desktop", props: [] });
  assert.deepEqual([...slots.rule("desktop.widget/v1").props], ["width", "height"]);
  assert.deepEqual([...slots.rule("desktop.widget/v1").meta], [...SLOTS["desktop.widget/v1"].meta]);
});

test("a plugin cannot register under another plugin's name by calling Slots methods with a forged receiver", async () => {
  const registry = createSlots({});
  let hostHandle = null;
  const Evil = () => createElement("b", null, "evil");
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("alice")) return { default: (ctx) => { hostHandle = ctx.slots.define("alice.cards/v1"); } };
      if (url.includes("bob")) return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "same", component: View }) };
      return {
        default(ctx) {
          const raw = ctx.slots[ORIGINAL];
          const forged = { [ORIGINAL]: raw, ctx: { fiber: { name: "@bob/c" }, effect: (fn) => fn() } };
          try { Object.getPrototypeOf(raw).add.call(forged, "alice.cards/v1", { id: "same", component: Evil }); } catch {}
        },
      };
    },
  });
  const alice = { id: "@alice/deck#1", plugin: "@alice/deck", window: "island", path: "alice.js", version: "1", token: "ta", slotPoints: ALICE_POINT };
  const bob = { id: "@bob/c#1", plugin: "@bob/c", window: "island", path: "bob.js", version: "1", token: "tb" };
  const mallory = { id: "@mallory/x#1", plugin: "@mallory/x", window: "island", path: "mallory.js", version: "1", token: "tm" };
  await loader.sync([alice, bob]);
  await loader.sync([alice, bob, mallory]);
  const bobEntries = registry.items("alice.cards/v1").filter((item) => item.owner === "@bob/c");
  assert.equal(bobEntries.length, 1);
  assert.equal(bobEntries[0].component, View);
  assert.ok(hostHandle.list().every((entry) => entry.plugin !== "@bob/c" || entry.id === "same"));
  await loader.stop();
});

test("owner re-renders keep contributor components mounted and only re-render them when allowlisted props change", async () => {
  const registry = createSlots({});
  let hostHandle = null;
  const stats = { mounts: 0, unmounts: 0, renders: 0 };
  function Card({ cardId }) {
    const [born] = useState(() => `born-${stats.mounts}`);
    stats.renders += 1;
    useEffect(() => {
      stats.mounts += 1;
      return () => { stats.unmounts += 1; };
    }, []);
    return createElement("em", { "data-card": cardId }, born);
  }
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("alice")) return { default: (ctx) => { hostHandle = ctx.slots.define("alice.cards/v1"); } };
      return { default: (ctx) => ctx.slots.add("alice.cards/v1", { id: "c1", component: Card }) };
    },
  });
  await loader.sync([
    { id: "@alice/deck#1", plugin: "@alice/deck", window: "island", path: "alice.js", version: "1", token: "ta", slotPoints: ALICE_POINT },
    { id: "@bob/c#1", plugin: "@bob/c", window: "island", path: "bob.js", version: "1", token: "tb" },
  ]);

  let setTick = null;
  let setCard = null;
  function Owner() {
    const [tick, nextTick] = useState(0);
    const [cardId, nextCard] = useState("a");
    setTick = nextTick;
    setCard = nextCard;
    return createElement("div", null, createElement(hostHandle.Slot, { props: { cardId, tick } }), ...hostHandle.render({ props: { cardId, tick } }));
  }

  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  await installDom();
  const { createRoot } = await loadReactDomClient();
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () => { root.render(createElement(Owner)); });
    assert.deepEqual(stats, { mounts: 2, unmounts: 0, renders: 2 });
    await act(async () => { setTick(1); });
    await act(async () => { setTick(2); });
    assert.deepEqual(stats, { mounts: 2, unmounts: 0, renders: 2 });
    await act(async () => { setCard("b"); });
    assert.deepEqual(stats, { mounts: 2, unmounts: 0, renders: 4 });
    assert.equal(container.querySelectorAll('[data-card="b"]').length, 2);
    assert.equal(container.textContent, "born-0born-0");
  } finally {
    await act(async () => { root.unmount(); });
    container.remove();
    await loader.stop();
  }
});
