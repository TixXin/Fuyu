import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { PluginTrayCards, TRAY_CARD_DEBOUNCE_MS, cardBody, isViewDocumentCard, viewCardBody } from "../src/app/tray.mjs";
import { connect } from "../src/host/rpc.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.method === undefined || !message.method.startsWith("pluginKernel.trayCard")) return;
    seen.push([message.method, message.params]);
    if (message.params?.card?.title === "full") return write({ id: message.id, error: { code: "limit", message: "The tray card has room for 4 plugin cards." } });
    write({ id: message.id, result: { changed: true } });
  });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), seen };
}

const manifest = (slots, commands) =>
  JSON.stringify({
    name: "@ann/pomodoro",
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "番茄钟", en: "Pomodoro" },
      description: { "zh-CN": "番茄钟", en: "A timer" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      slots,
      commands: commands.map((id) => ({ id, title: { "zh-CN": id, en: id } })),
      inject: { required: ["tray"] },
    },
  });

async function start(slots = ["tray-menu.card/v1"], commands = ["pause", "start"]) {
  globalThis.trayProbe = null;
  const rust = fakeRust();
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/pomodoro"\n  source: market\n',
    "data/packages/@ann/pomodoro/package.json": manifest(slots, commands),
    "data/packages/@ann/pomodoro/icon.svg": "<svg/>",
    "data/packages/@ann/pomodoro/host.mjs": ['export const name = "pomodoro";', 'export const inject = ["tray"];', "export function apply(ctx) {", "  globalThis.trayProbe = ctx;", "}"].join("\n"),
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data"), rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, rust, ctx: globalThis.trayProbe };
}

test("a plugin's card goes to Rust under its id and display name, once while it is unchanged", async () => {
  const { rust, ctx } = await start();
  const status = { kind: "status", title: "Focus", value: "12:30", caption: "round 2", tone: "accent" };
  assert.deepEqual(await ctx.tray.card.set(status), { sent: true });
  assert.deepEqual(await ctx.tray.card.set(status), { sent: false });
  assert.equal(rust.seen.length, 1);
  const [method, params] = rust.seen[0];
  assert.equal(method, "pluginKernel.trayCardSet");
  assert.match(params.name, /^(Pomodoro|番茄钟)$/);
  assert.deepEqual({ ...params, name: "" }, { plugin: "@ann/pomodoro", name: "", card: status });
});

test("changes inside the debounce window are held and only the last one is sent", async () => {
  const { rust, ctx } = await start();
  await ctx.tray.card.set({ kind: "status", value: "12:30" });
  assert.deepEqual(await ctx.tray.card.set({ kind: "status", value: "12:29" }), { sent: false, queued: true });
  await ctx.tray.card.set({ kind: "status", value: "12:28" });
  assert.equal(rust.seen.length, 1);
  await until(() => rust.seen.length === 2, TRAY_CARD_DEBOUNCE_MS + 2000);
  assert.deepEqual(rust.seen[1][1].card, { kind: "status", value: "12:28" });
});

test("clear tells Rust to take the card off, and the card can be set again at once", async () => {
  const { rust, ctx } = await start();
  await ctx.tray.card.set({ kind: "status", value: "1" });
  await ctx.tray.card.clear();
  await ctx.tray.card.set({ kind: "status", value: "1" });
  assert.deepEqual(
    rust.seen.map(([method]) => method),
    ["pluginKernel.trayCardSet", "pluginKernel.trayCardClear", "pluginKernel.trayCardSet"],
  );
});

test("a card needs the slot in the manifest, and its buttons only name the plugin's own commands", async () => {
  const { ctx } = await start();
  await assert.rejects(ctx.tray.card.set({ kind: "list", items: [{ id: "a", title: "A", action: { command: "format-disk", label: "Go" } }] }), { code: "bad-params", message: /format-disk/ });
  await assert.rejects(ctx.tray.card.set({ kind: "controls", controls: [{ kind: "button", id: "go", label: "Go", command: "nope" }] }), { code: "bad-params", message: /nope/ });
  const bare = await start([]);
  await assert.rejects(bare.ctx.tray.card.set({ kind: "status", value: "1" }), { code: "no-slot", message: /tray-menu\.card\/v1/ });
});

test("Rust's refusal reaches the plugin with its code", async () => {
  const { ctx } = await start();
  await assert.rejects(ctx.tray.card.set({ kind: "status", title: "full", value: "1" }), { code: "limit" });
});

test("when the plugin stops, Rust is told to take its card off", async () => {
  const { host, rust, ctx } = await start();
  await ctx.tray.card.set({ kind: "status", value: "1" });
  await host.stop();
  await until(() => rust.seen.some(([method, params]) => method === "pluginKernel.trayCardClear" && params.plugin === "@ann/pomodoro"));
});

test("cards are checked before they leave the plugin", () => {
  assert.throws(() => cardBody(null), { code: "bad-params" });
  assert.throws(() => cardBody({ kind: "gauge" }), { code: "bad-params", message: /kind/ });
  assert.throws(() => cardBody({ kind: "status", value: " " }), { message: /value/ });
  assert.throws(() => cardBody({ kind: "status", value: "1", tone: "pink" }), { message: /tone/ });
  assert.throws(() => cardBody({ kind: "list", items: "no" }), { message: /items/ });
  assert.throws(() => cardBody({ kind: "list", items: [{ id: "a" }] }), { message: /title/ });
  assert.throws(() => cardBody({ kind: "controls", controls: [{ kind: "slider", id: "v", label: "V", method: "m", value: 1, min: 0, max: 2 }] }), { message: /button/ });
  assert.deepEqual(cardBody({ kind: "controls", controls: [{ kind: "toggle", id: "t", label: "T", method: "m", value: true }, { kind: "button", id: "go", label: "Go", command: "start" }] }), { kind: "controls", controls: [{ id: "go", label: "Go", command: "start" }] });
  const phone = { kind: "list", items: [{ id: "a", title: "A", icon: "clock", action: { method: "open", label: "Open" } }], staleAfterMs: 60000 };
  assert.deepEqual(cardBody(phone), { kind: "list", items: [{ id: "a", title: "A" }] });
  assert.throws(() => cardBody({ kind: "controls", controls: [{ kind: "button", id: "go", label: "Go", method: "run" }] }), { message: /button/ });
  assert.deepEqual(cardBody({ kind: "list", title: "Up next", items: [{ id: "a", title: "A", caption: "soon", action: { command: "start", label: "Go" } }] }), { kind: "list", title: "Up next", items: [{ id: "a", title: "A", caption: "soon", action: { command: "start", label: "Go" } }] });
});

test("without a connection to the island the card says not-ready", async () => {
  const cards = new PluginTrayCards();
  await assert.rejects(cards.ask("set", {}), { code: "not-ready" });
});

test("fuyu-view/v1 documents are accepted, adapted to tray capabilities, and checked against declared commands", async () => {
  const doc = {
    protocol: "fuyu-view/v1",
    id: "pomo",
    title: { "zh-CN": "番茄钟", en: "Pomodoro" },
    block: {
      type: "controls",
      items: [
        { kind: "toggle", id: "auto", label: "Auto", value: true, action: { id: "t", title: "Auto", dispatch: { kind: "callback", action: "toggle" } } },
        { kind: "button", id: "go", label: "Start", action: { id: "s", title: "Start", dispatch: { kind: "command", command: "start" } } },
        { kind: "button", id: "copy", label: "Copy", action: { id: "c", title: "Copy", dispatch: { kind: "copy", text: "25:00" } } },
      ],
    },
  };
  assert.equal(isViewDocumentCard(doc), true);
  const adapted = viewCardBody(doc, { commands: ["start", "pause"] }, "en");
  assert.equal(adapted.protocol, "fuyu-view/v1");
  assert.equal(adapted.block.type, "controls");
  assert.deepEqual(
    adapted.block.items.map((item) => item.id),
    ["go", "copy"],
  );
  assert.throws(
    () =>
      viewCardBody(
        {
          protocol: "fuyu-view/v1",
          block: {
            type: "metric",
            value: "1",
            label: "X",
            actions: [{ id: "bad", title: "Bad", dispatch: { kind: "command", command: "undeclared" } }],
          },
        },
        { commands: ["start"] },
      ),
    { code: "bad-params", message: /undeclared/ },
  );
  const { rust, ctx } = await start();
  assert.deepEqual(await ctx.tray.card.set(doc), { sent: true });
  const [method, params] = rust.seen.at(-1);
  assert.equal(method, "pluginKernel.trayCardSet");
  assert.equal(params.card.protocol, "fuyu-view/v1");
  assert.equal(params.card.block.type, "controls");
});
