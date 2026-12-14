import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { createNoticeDelivery } from "../../../src/desktop/ui/features/messages/host/delivery.mjs";
import { normalizeArrivalNotice } from "../../../src/desktop/ui/features/messages/host/sources.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SERVICES = import.meta.resolve("@fuyu/plugin-services");
const CALLER = `import { messagesV1 } from ${JSON.stringify(SERVICES)};
export const name = "focus-clock";
export const inject = ["messages/v1"];
export function apply(ctx) {
  const messages = ctx.services.get(messagesV1);
  globalThis.focusClock = { messages, actions: [] };
  messages.on("action", (event) => globalThis.focusClock.actions.push(event));
}
`;
const NOTICE = { source: "focus-clock", pluginId: "focus-clock", title: "专注完成", body: "2/8", receivedAt: 1700000000000, actions: ["开始休息", "跳过"] };
const SENT = { sender: "focus-clock", title: "专注完成", body: "2/8", actions: ["开始休息", "跳过"], brief: false };
const ASKED = { pluginId: "focus-clock", pluginName: null, notice: SENT };

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeKernel(answer) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const asked = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (id === undefined) return;
    if (method !== "messages.notify") return write({ id, error: { code: "no-method", message: method } });
    asked.push(params);
    write({ id, ...answer(params) });
  });
  return {
    asked,
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    emit: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function open(answer) {
  const dir = mkdtempSync(join(tmpdir(), "plugin-notice-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "caller.mjs"), CALLER);
  writeFileSync(join(dir, "plugins.yml"), "- id: focus-clock\n  name: ./caller.mjs\n");
  globalThis.focusClock = null;
  const kernel = fakeKernel(answer);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: kernel.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, kernel, notify: (notice = NOTICE) => globalThis.focusClock.messages.notify(notice) };
}

function island(host, reply) {
  const shown = [];
  const detach = host.islandControl.attachWindows({
    connected: () => ["island"],
    publish: (_name, data) => {
      shown.push(data.notice?.title);
      const result = reply(data);
      if (result) host.islandControl.settle({ id: data.id, ...result }, "island");
    },
  });
  return { shown, detach };
}

async function until(check) {
  for (let tries = 0; tries < 400 && !check(); tries += 1) await new Promise((resolve) => setTimeout(resolve, 5));
  assert.ok(check());
}

const system = (shown) => () => ({ result: { route: "system", shown } });
const onIsland = () => ({ result: { route: "island", shown: false } });

test("with the island closed a plugin's notice goes to the kernel's outlet once and reports what the system did", async () => {
  let answer = system(true);
  const { kernel, notify } = await open((params) => answer(params));
  assert.deepEqual(await notify(), { shown: true, receivedAt: 1700000000000 });
  assert.deepEqual(kernel.asked, [ASKED]);

  answer = system(false);
  assert.equal((await notify()).shown, false);

  answer = () => ({ error: { code: "failed", message: "no notification center" } });
  assert.equal((await notify()).shown, false);
  assert.equal(kernel.asked.length, 3);
});

test("the plugin that called is named to the kernel, whatever the notice claims", async () => {
  const { kernel, notify } = await open(system(true));
  await notify({ ...NOTICE, pluginId: "someone-else" });
  assert.deepEqual(kernel.asked, [{ ...ASKED, notice: { ...SENT, sender: "someone-else" } }]);
});

test("a short notice is marked by its own layout so the kernel keeps it on the island, unless it has buttons", async () => {
  const { kernel, notify } = await open(({ notice }) => system(!notice.brief)());
  assert.equal((await notify({ ...NOTICE, layout: "inline", actions: [] })).shown, false);
  assert.equal((await notify({ ...NOTICE, layout: "inline" })).shown, true);
  assert.equal((await notify({ ...NOTICE, actions: [] })).shown, true);
  assert.deepEqual(kernel.asked.map(({ notice }) => notice.brief), [true, false, false]);
});

test("the kernel gets the plugin's own name in the user's language, and a built-in sender speaks for the plugin it names", async () => {
  const SOURCE = Symbol.for("fuyu.plugin-source");
  const asked = [];
  const entry = (id, source, displayName) => ({ options: { id, [SOURCE]: { source, displayName } } });
  const ctx = {
    loader: { entries: () => [entry("@fuyu/pomodoro", "market", { "zh-CN": "番茄钟", en: "Pomodoro" }), entry("device-events", "builtin", null)] },
    locale: { current: "zh-CN" },
    rust: { call: async (_method, params) => (asked.push(params), { route: "system", shown: true }) },
    setTimeout,
  };
  const deliver = createNoticeDelivery(ctx, () => null);
  assert.equal(await deliver(normalizeArrivalNotice(NOTICE), { plugin: "@fuyu/pomodoro" }), true);
  ctx.locale.current = "en-US";
  await deliver(normalizeArrivalNotice({ ...NOTICE, pluginId: "@fuyu/pomodoro" }), { plugin: "device-events" });
  assert.deepEqual(asked.map(({ pluginId, pluginName }) => [pluginId, pluginName]), [["@fuyu/pomodoro", "番茄钟"], ["@fuyu/pomodoro", "Pomodoro"]]);
});

test("an open island keeps showing the notice itself, and its no is final", async () => {
  const { host, kernel, notify } = await open(system(true));
  let value = true;
  const { shown } = island(host, () => ({ value }));
  assert.equal((await notify()).shown, true);
  value = false;
  assert.equal((await notify()).shown, false);
  assert.equal(shown.length, 2);
  assert.deepEqual(kernel.asked, []);
});

test("a notice caught by a closing island moves on to the outlet", async () => {
  const { host, kernel, notify } = await open(system(true));
  const { shown, detach } = island(host, () => null);
  const sent = notify();
  await until(() => shown.length === 1);
  detach();
  assert.equal((await sent).shown, true);
  assert.equal(kernel.asked.length, 1);
});

test("a notice sent while the island is opening waits for its page and is shown once", async () => {
  const { host, kernel, notify } = await open(onIsland);
  const sent = notify();
  await until(() => kernel.asked.length >= 1);
  let ready = false;
  const { shown } = island(host, () => (ready ? { value: true } : ((ready = true), { error: { code: "not-ready", message: "the island cannot show notices yet" } })));
  assert.equal((await sent).shown, true);
  assert.equal(shown.length, 2);
});

test("a notice waiting for an island that closes again goes to the outlet", async () => {
  let closed = false;
  const { kernel, notify } = await open(() => (closed ? system(true)() : onIsland()));
  const sent = notify();
  await until(() => kernel.asked.length >= 1);
  closed = true;
  assert.equal((await sent).shown, true);
});

test("an open island that never answers is not asked twice", async () => {
  const { host, kernel, notify } = await open(onIsland);
  host.islandControl.noticeTimeoutMs = 20;
  const { shown } = island(host, () => null);
  assert.equal((await notify()).shown, false);
  assert.equal(shown.length, 1);
  assert.equal(kernel.asked.length, 1);
});

test("a button pressed on the system notification reaches the plugin like one on the island", async () => {
  const { kernel } = await open(system(true));
  kernel.emit("messages.noticeAction", { pluginId: "focus-clock", action: "开始休息" });
  await until(() => globalThis.focusClock.actions.length === 1);
  assert.deepEqual(globalThis.focusClock.actions, [{ pluginId: "focus-clock", source: "focus-clock", action: "开始休息" }]);
});
