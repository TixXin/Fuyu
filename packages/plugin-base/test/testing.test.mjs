import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { defineService } from "@fuyu/plugin-base/services";
import { createTestHost, json, PLUGIN_ENV } from "@fuyu/plugin-base/testing";
import { Busy } from "../src/testing/busy.mjs";
import { workspace } from "./workspace.mjs";

const feedV1 = defineService("ann.feed/v1", { methods: { latest: true, mark: true }, events: { changed: true } });

const HOST = `import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { defineService, secretsV1 } from "@fuyu/plugin-base/services";
const feedV1 = defineService("ann.feed/v1", { methods: { latest: true, mark: true }, events: { changed: true } });
export const name = "@ann/probe";
export const inject = { clients: null, commands: null, "ann.feed/v1": null, locale: { required: false } };
export function apply(ctx) {
  const feed = ctx.services.get(feedV1);
  let ticks = 0;
  ctx.setInterval(() => ctx.clients.publish("tick", { ticks: ++ticks, label: ctx.config.get().label }), ctx.config.get().every);
  ctx.config.onChange((values) => ctx.clients.publish("config", values));
  feed.on("changed", (data) => ctx.clients.publish("feed", data));
  ctx.clients.handle("refresh", () => {
    void (async () => {
      const items = await (await ctx.http.fetch("https://api.example.com/items?page=1")).json();
      await feed.mark({ count: items.length });
      ctx.clients.publish("items", items);
    })();
    return { started: true };
  });
  ctx.clients.handle("fetch", async ({ url }) => {
    try {
      return { status: (await ctx.http.fetch(url)).status };
    } catch (error) {
      return { failed: error.code ?? error.name, message: error.message };
    }
  });
  ctx.clients.handle("save", ({ text }) => writeFileSync(join(ctx.dataDir, "saved.json"), JSON.stringify({ text })));
  ctx.clients.handle("load", () => (existsSync(join(ctx.dataDir, "saved.json")) ? JSON.parse(readFileSync(join(ctx.dataDir, "saved.json"), "utf8")) : null));
  ctx.clients.handle("secret", async ({ key, value }) => {
    const secrets = ctx.services.get(secretsV1);
    if (value) await secrets.set({ name: key, value });
    return (await secrets.get({ name: key })).value;
  });
  ctx.clients.handle("open", (spec) => ctx.windows.create(spec));
  ctx.windows.onEvent((event) => ctx.clients.publish("window", event));
  ctx.clients.handle("later", ({ ms }) => ctx.sleep(ms).then(() => "woke"));
  ctx.clients.handle("whoami", (_params, caller) => ({ window: caller.window, locale: ctx.locale?.current ?? null, at: new Date(0) }));
  ctx.commands.register("ping", (args) => ({ pong: args ?? null }), { title: { "zh-CN": "试", en: "Ping" } });
}
`;

const MANIFEST = {
  name: "@ann/probe",
  version: "1.0.0",
  type: "module",
  license: "MIT",
  repository: "github:ann/probe",
  engines: { fuyu: ">=0.3.0" },
  fuyu: {
    manifest: 1,
    displayName: { "zh-CN": "探针", en: "Probe" },
    description: { "zh-CN": "测试用插件", en: "A plugin for tests" },
    icon: "icon.png",
    categories: ["utilities"],
    host: "dist/host.js",
    config: "config.schema.json",
    inject: { required: ["clients", "commands", "ann.feed/v1"], optional: ["locale"] },
    commands: [{ id: "ping", title: { "zh-CN": "试", en: "Ping" } }],
    network: ["api.example.com"],
  },
};

const SCHEMA = { type: "object", properties: { every: { type: "integer", default: 1000, minimum: 10 }, label: { type: "string", default: "plain" } } };

const made = workspace({ "package.json": JSON.stringify(MANIFEST), "dist/host.js": HOST, "icon.png": "", "config.schema.json": JSON.stringify(SCHEMA) });
after(() => made.remove());

async function open(t, options = {}) {
  const host = await createTestHost({ plugin: made.dir, ...options });
  t.after(() => host.stop());
  return host;
}

test("a plugin waiting for a service says so, and starts once the test provides a fake", async (t) => {
  const host = await open(t);
  assert.throws(() => host.expectStatus("running"), (error) => error.code === "ERR_ASSERTION" && /waiting, expected running/.test(error.message) && /waits for ann\.feed\/v1/.test(error.message));
  const feed = host.provide(feedV1, { mark: ({ count }) => ({ marked: count }) });
  await host.idle();
  assert.equal(host.expectStatus().state, "running");

  host.fetch.route("https://api.example.com/items", json([{ id: 1 }, { id: 2 }]));
  assert.deepEqual(await host.call("refresh"), { started: true });
  await host.idle();
  assert.deepEqual(host.expectPublished("items"), [{ id: 1 }, { id: 2 }], "idle waited for the request, the service call and the publish after them");
  assert.deepEqual(host.expectCalled(feedV1, "mark", { count: 2 }).plugin, "@ann/probe");
  assert.deepEqual(host.fetch.requests.map((request) => [request.method, request.url]), [["GET", "https://api.example.com/items?page=1"]]);

  feed.emit("changed", { at: 1 });
  await host.idle();
  assert.deepEqual(host.expectPublished("feed"), { at: 1 });
  await assert.rejects(host.ctx.services.get(feedV1).latest(), (error) => error.code === "not-faked" && /host\.provide/.test(error.message));
  assert.throws(() => host.expectCalled(feedV1, "mark", { count: 9 }), /did not call ann\.feed\/v1 mark with \{ count: 9 \}; calls made:[\s\S]*count: 2/);
});

test("the network goes to the fake only for declared hosts; unanswered requests fail like a dropped network", async (t) => {
  const host = await open(t, { services: [[feedV1, {}]], fetch: 204 });
  assert.deepEqual(await host.call("fetch", { url: "https://api.example.com/anything" }), { status: 204 });
  assert.deepEqual(await host.call("fetch", { url: "https://evil.example.net/x" }), { failed: "undeclared-network", message: "plugin @ann/probe fetched undeclared host evil.example.net" });
  assert.deepEqual(host.status().undeclared, { network: ["evil.example.net"] });
  assert.equal(host.fetch.requests.length, 1, "an undeclared host never reaches the fake");
  host.fetch.reset().route("POST https://api.example.com/items", 201);
  assert.deepEqual(await host.call("fetch", { url: "https://api.example.com/items" }), { failed: "TypeError", message: "fetch failed: no fake answer for GET https://api.example.com/items; add one with host.fetch.route(url, reply)" });
  host.fetch.route(/items$/, () => {
    throw new TypeError("fetch failed");
  });
  assert.deepEqual(await host.call("fetch", { url: "https://api.example.com/items" }), { failed: "TypeError", message: "fetch failed" });
});

test("ctx timers run on the fake clock only, and stop with the plugin", async (t) => {
  const host = await open(t, { services: [[feedV1, {}]], config: { every: 250, label: "seeded" }, now: Date.UTC(2026, 0, 1) });
  assert.equal(host.clock.now(), Date.UTC(2026, 0, 1));
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.equal(host.published.filter((message) => message.topic === "tick").length, 0, "real time does not move the plugin's interval");
  assert.deepEqual(host.clock.timers().map(({ delay, repeat }) => [delay, repeat]), [[250, true]]);
  await host.clock.advance(1000);
  assert.deepEqual(host.published.filter((message) => message.topic === "tick").map((message) => message.data), [1, 2, 3, 4].map((ticks) => ({ ticks, label: "seeded" })));

  const woke = host.call("later", { ms: 5000 });
  await host.idle();
  await host.clock.advance(4999);
  assert.equal(await Promise.race([woke, Promise.resolve("asleep")]), "asleep");
  await host.clock.advance(1);
  assert.equal(await woke, "woke");

  assert.deepEqual(await host.setConfig({ label: "changed" }), { every: 250, label: "changed" });
  assert.deepEqual(host.expectPublished("config"), { every: 250, label: "changed" });
  await assert.rejects(host.setConfig({ every: 1 }), /must be >= 10/);
  assert.deepEqual(host.readJson("config.json"), { every: 250, label: "changed" });

  await host.disable();
  host.expectStatus("disabled");
  assert.equal(host.clock.pending(), 0, "turning the plugin off cleared its interval");
  await host.enable();
  host.expectStatus("running");
  assert.equal(host.clock.pending(), 1);
});

test("window methods, commands, data, secrets, windows and the language go through the real host", async (t) => {
  const host = await open(t, { services: [[feedV1, {}]], secrets: { token: "s3cret" }, data: { "notes/a.txt": "hi" }, locale: "en" });
  assert.deepEqual(await host.call("whoami", null, { window: "settings" }), { window: "settings", locale: "en", at: "1970-01-01T00:00:00.000Z" });
  await host.setLocale("zh-CN");
  assert.equal((await host.call("whoami")).locale, "zh-CN");
  assert.deepEqual(await host.command("ping", { n: 1 }), { pong: { n: 1 } });
  assert.equal(host.readData("notes/a.txt"), "hi");
  assert.equal(host.dataDir, join(host.dir, "data", "@ann", "probe"));

  await host.call("save", { text: "kept" });
  await host.restart();
  host.expectStatus("running");
  assert.deepEqual(await host.call("load"), { text: "kept" }, "the data folder survives a restart");

  assert.equal(await host.call("secret", { key: "token" }), "s3cret");
  assert.equal(await host.call("secret", { key: "other", value: "v" }), "v");
  assert.deepEqual(host.secrets(), { token: "s3cret", other: "v" });

  await host.call("open", { id: "panel", width: 300 });
  assert.deepEqual((await host.windows()).map(({ id, width }) => [id, width]), [["panel", 300]]);
  await host.windowEvent("panel", "closed");
  assert.deepEqual(await host.windows(), []);
  assert.deepEqual(host.expectPublished("window"), { windowId: "panel", type: "closed" });
});

test("createTestHost says what is missing when it cannot find a built plugin", async () => {
  const saved = process.env[PLUGIN_ENV];
  delete process.env[PLUGIN_ENV];
  try {
    await assert.rejects(createTestHost(), /run the tests with "fuyu-plugin test"/);
  } finally {
    if (saved !== undefined) process.env[PLUGIN_ENV] = saved;
  }
  const source = workspace({ "package.json": JSON.stringify(MANIFEST) });
  try {
    await assert.rejects(createTestHost({ plugin: source.dir }), /is not built: dist\/host\.js is missing/);
  } finally {
    source.remove();
  }
});

test("Busy.quiet tolerates a slow before() settle when idle, but rejects hung work or endless churn", async () => {
  const slowSettle = new Busy();
  let calls = 0;
  await slowSettle.quiet({
    timeoutMs: 25,
    before: async () => {
      calls += 1;
      if (calls === 1) await new Promise((resolve) => setTimeout(resolve, 60));
    },
  });
  assert.ok(calls >= 1);

  const hung = new Busy();
  hung.track("stuck fetch", new Promise(() => {}));
  await assert.rejects(hung.quiet({ timeoutMs: 30 }), /the plugin is still busy after 30 ms: waiting on stuck fetch/);

  const churning = new Busy();
  let active = true;
  const keepGoing = () => {
    if (!active) return;
    churning.track("loop", new Promise((resolve) => setImmediate(resolve)).then(keepGoing));
  };
  keepGoing();
  try {
    await assert.rejects(churning.quiet({ timeoutMs: 40 }), /the plugin is still busy after 40 ms: it keeps starting new work/);
  } finally {
    active = false;
  }
});
