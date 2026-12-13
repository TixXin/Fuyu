import assert from "node:assert/strict";
import { test } from "node:test";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { normalizeCard, normalizeSurfacePayload } from "../../../plugins/v3/official/mobile-bridge/src/mobileService.ts";
import { mainAction, viewCard, viewMethods } from "../../../plugins/v3/official/mobile-bridge/src/viewCard.ts";

const PLUGIN = "@ann/downloads";

const view = (extra = {}) => ({
  type: "list",
  navigationTitle: { "zh-CN": "下载", en: "Downloads" },
  sections: [
    {
      id: "now",
      items: [
        { id: "a", title: "ubuntu.iso", subtitle: "40%", icon: "folder", accessories: [{ text: "3 MB/s" }, { icon: "x" }, { text: "2 min" }], actions: [{ id: "copy", title: "复制", copy: "x" }, { id: "pause", title: { "zh-CN": "暂停", en: "Pause" }, primary: true }] },
        { id: "b", title: "old.zip", actions: [{ id: "remove", title: "Remove", style: "destructive" }] },
        { id: "c", title: "plain" },
      ],
    },
    { items: [{ id: "a", title: "dup" }, { id: "", title: "no id" }, { id: "d", title: "   " }] },
  ],
});

test("a list view becomes a phone list card with one main action per item", () => {
  const built = viewCard(view(), "zh-CN", 60_000);
  assert.deepEqual(built.card, {
    kind: "list",
    title: "下载",
    items: [
      { id: "a", title: "ubuntu.iso", caption: "40% · 3 MB/s · 2 min", icon: "folder", action: { method: "run", label: "暂停" } },
      { id: "b", title: "old.zip", action: { method: "runDanger", label: "Remove" } },
      { id: "c", title: "plain" },
    ],
    staleAfterMs: 60_000,
  });
  assert.deepEqual(built.items.get("a"), { section: "now", action: { id: "pause", title: "暂停", destructive: false } });
  assert.equal(built.items.get("c").action, null);
  assert.equal(viewCard(view(), "en").card.title, "Downloads");
  assert.equal(viewCard(view(), "en").card.items[0].action.label, "Pause");
});

test("non-list views downgrade transparently through fuyu-view/v1, host-side actions are skipped, and a card holds at most 50 items", () => {
  const gridBuilt = viewCard({ type: "grid", navigationTitle: "Icons", sections: [] }, "en");
  assert.equal(gridBuilt.view.protocol, "fuyu-view/v1");
  assert.equal(gridBuilt.view.block.type, "metric");
  assert.equal(gridBuilt.card.kind, "status");
  assert.ok(gridBuilt.warnings.some((warning) => warning.code === "block-downgraded"));

  const detailBuilt = viewCard({ type: "detail", navigationTitle: "Notes", markdown: "x" }, "en");
  assert.equal(detailBuilt.view.protocol, "fuyu-view/v1");
  assert.equal(detailBuilt.view.block.type, "metric");
  assert.equal(detailBuilt.card.kind, "status");

  assert.equal(mainAction([{ id: "open", title: "Open", openUrl: "https://example.com" }], "en"), null);
  assert.equal(mainAction([{ id: "one", title: "One" }, { id: "two", title: "Two", primary: true }], "en").id, "two");
  const many = { type: "list", sections: [{ items: Array.from({ length: 80 }, (_, index) => ({ id: `i${index}`, title: `Item ${index}` })) }] };
  assert.equal(viewCard(many, "en").card.items.length, 50);
});

test("fuyu-view/v1 documents adapt natively for mobile-bridge and fuyu.mobile/v1 registration", () => {
  const v1Controls = {
    protocol: "fuyu-view/v1",
    id: "audio",
    title: { "zh-CN": "音量", en: "Audio" },
    staleAfterMs: 20_000,
    block: {
      type: "controls",
      items: [
        { kind: "toggle", id: "mute", label: "Mute", value: false, action: { id: "m", title: "Mute", dispatch: { kind: "callback", action: "setMute" } } },
        { kind: "button", id: "reset", label: "Reset", action: { id: "r", title: "Reset", destructive: true, dispatch: { kind: "command", command: "audio.reset" } } },
      ],
    },
  };
  const built = viewCard(v1Controls, "en");
  assert.equal(built.view.protocol, "fuyu-view/v1");
  assert.equal(built.view.block.type, "controls");
  assert.equal(built.card.kind, "controls");
  assert.equal(built.items.get("mute").action.destructive, false);
  assert.equal(built.items.get("reset").action.destructive, true);
  assert.equal(built.items.get("reset").action.dispatchKind, "command");

  const declared = { id: "audio", level: "write", methods: ["setMute"] };
  const payload = normalizeSurfacePayload(
    {
      protocol: "fuyu-view/v1",
      title: "Audio",
      block: {
        type: "controls",
        items: [{ kind: "toggle", id: "mute", label: "Mute", value: true, action: { id: "m", title: "Mute", dispatch: { kind: "callback", action: "setMute" } } }],
      },
    },
    declared,
    "en",
  );
  assert.equal(payload.view.protocol, "fuyu-view/v1");
  assert.equal(payload.card.kind, "controls");
  assert.equal(payload.card.controls[0].method, "setMute");
});

test("the surface level decides which view methods the phone sees", () => {
  assert.deepEqual(viewMethods("read").map((item) => item.name), ["refresh"]);
  assert.deepEqual(viewMethods("write"), [{ name: "refresh", level: "read" }, { name: "run", level: "write" }]);
  assert.deepEqual(viewMethods("control").map((item) => `${item.name}:${item.level}`), ["refresh:read", "run:write", "runDanger:control"]);
});

test("registered cards keep staleAfterMs inside its bounds and take list item icons", () => {
  const declared = { id: "quotes", level: "read", methods: ["list"] };
  assert.equal(normalizeCard({ kind: "status", value: "12", staleAfterMs: 5 }, declared).staleAfterMs, 10_000);
  assert.equal(normalizeCard({ kind: "status", value: "12", staleAfterMs: 1e12 }, declared).staleAfterMs, 86_400_000);
  assert.equal(normalizeCard({ kind: "status", value: "12" }, declared).staleAfterMs, undefined);
  assert.throws(() => normalizeCard({ kind: "status", value: "12", staleAfterMs: "soon" }, declared), /staleAfterMs/);
  assert.equal(normalizeCard({ kind: "list", items: [{ id: "a", title: "A", icon: "cloud-sun" }] }, declared).items[0].icon, "cloud-sun");
  assert.throws(() => normalizeCard({ kind: "list", items: [{ id: "a", title: "A", icon: "../x" }] }, declared), /icon/);
});

function setup({ level = "write", fail = false } = {}) {
  const calls = [];
  let current = view();
  const commands = {
    async view(params) {
      calls.push(["view", params.viewId ?? null]);
      if (fail) throw Object.assign(new Error("boom"), { code: "failed" });
      return { viewId: params.viewId ?? "view-1", view: current };
    },
    async action(params) {
      calls.push(["action", params.action, params.item]);
      return { message: "done" };
    },
    async closeView(params) {
      calls.push(["close", params.viewId]);
      return { closed: true };
    },
  };
  const asked = [];
  const audited = [];
  const grants = {
    async surfaces() {
      return { plugins: [{ plugin: PLUGIN, displayName: { en: "Downloads" }, surfaces: [{ id: "queue", level, methods: [], view: "downloads.list", staleAfterMs: 30_000 }] }] };
    },
    async grants() {
      return { grants: [] };
    },
    async authorize(site) {
      asked.push(site);
    },
    async record(site) {
      audited.push(site);
    },
  };
  const hub = new SurfaceHub(grants);
  hub.commands = commands;
  hub.granted = new Map([[PLUGIN, { pluginId: PLUGIN, read: true, write: true, control: true }]]);
  return { hub, calls, asked, audited, set: (next) => (current = next) };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 10));

test("a view surface lists its cached card, refreshes in the background and announces the change", async () => {
  const { hub, calls } = setup();
  const emitted = [];
  hub.gateway = { emit: async (name, data) => emitted.push([name, data]) , listDevices: () => [{ id: "p1", name: "Phone", link: "lan" }] };
  const first = (await hub.list()).surfaces.find((item) => item.plugin === PLUGIN);
  assert.equal(first.card, null);
  assert.deepEqual(first.methods.map((item) => item.name), ["refresh", "run"]);
  await settle();
  assert.deepEqual(emitted.at(-1), ["surfaces.changed", { list: true }]);
  const second = (await hub.list()).surfaces.find((item) => item.plugin === PLUGIN);
  assert.equal(second.card.items.length, 3);
  assert.equal(second.card.staleAfterMs, 30_000);
  assert.equal(typeof second.updatedAt, "number");
  assert.equal(calls.filter(([name]) => name === "view").length, 1);
});

test("run goes to the item's main action on the write level and refresh refetches", async () => {
  const { hub, calls, asked, audited } = setup();
  hub.gateway = { emit: async () => 0, listDevices: () => [{ id: "p1", name: "Phone", link: "lan" }] };
  await hub.list();
  await settle();
  const target = { plugin: PLUGIN, surface: "queue" };
  const done = await hub.call({ ...target, method: "run", params: { id: "a" } }, "p1");
  assert.deepEqual(done, { ok: true, message: "done" });
  assert.deepEqual(calls.find(([name]) => name === "action"), ["action", "pause", { id: "a", section: "now" }]);
  assert.equal(asked.at(-1).level, "write");
  assert.equal(audited.at(-1).method, "run");
  await assert.rejects(hub.call({ ...target, method: "run", params: { id: "b" } }, "p1"), { code: "BAD_PARAMS" });
  await assert.rejects(hub.call({ ...target, method: "run", params: { id: "c" } }, "p1"), { code: "NOT_FOUND" });
  await assert.rejects(hub.call({ ...target, method: "run", params: { id: "zzz" } }, "p1"), { code: "NOT_FOUND" });
  await assert.rejects(hub.call({ ...target, method: "runDanger", params: { id: "b" } }, "p1"), { code: "NOT_DECLARED" });
  const before = calls.filter(([name]) => name === "view").length;
  const refreshed = await hub.call({ ...target, method: "refresh" }, "p1");
  assert.equal(refreshed.card.items.length, 3);
  assert.ok(calls.filter(([name]) => name === "view").length > before);
});

test("a control surface offers runDanger for destructive actions, and a failing view reports its error", async () => {
  const control = setup({ level: "control" });
  control.hub.gateway = { emit: async () => 0, listDevices: () => [{ id: "p1", name: "Phone", link: "lan" }] };
  await control.hub.list();
  await settle();
  const done = await control.hub.call({ plugin: PLUGIN, surface: "queue", method: "runDanger", params: { id: "b" } }, "p1");
  assert.equal(done.ok, true);
  assert.equal(control.asked.at(-1).level, "control");
  const broken = setup({ fail: true });
  broken.hub.gateway = { emit: async () => 0, listDevices: () => [] };
  await broken.hub.list();
  await settle();
  const listed = (await broken.hub.list()).surfaces.find((item) => item.plugin === PLUGIN);
  assert.equal(listed.card, null);
  assert.equal(listed.error.code, "failed");
  await assert.rejects(broken.hub.call({ plugin: PLUGIN, surface: "queue", method: "refresh" }, "p1"), { code: "FAILED" });
});

test("a surface that goes away closes its view", async () => {
  const { hub, calls } = setup();
  hub.gateway = { emit: async () => 0, listDevices: () => [] };
  await hub.list();
  await settle();
  hub.grants.surfaces = async () => ({ plugins: [] });
  await hub.list();
  assert.deepEqual(calls.filter(([name]) => name === "close"), [["close", "view-1"]]);
});
