import assert from "node:assert/strict";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { config, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function plugin(name, app, host) {
  return {
    [`${name}/package.json`]: JSON.stringify({
      name: `@ann/${name}`,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/plugins",
      engines: { fuyu: ">=0.5.0" },
      fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "按需", en: "On demand" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
    }),
    [`${name}/host.mjs`]: host,
  };
}

const dev = (name, disabled = false) => ({ id: JSON.stringify(`@ann/${name}`), name: `./${name}/host.mjs`, disabled, extra: `  source: dev\n  path: ./${name}\n` });

async function host(files, names, disabled = []) {
  const space = workspace({ ...files, "plugins.yml": config(names.map((name) => dev(name, disabled.includes(name)))) });
  const started = await startHost({ dir: space.dir });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  return started;
}

const stateOf = (started, id) => started.status().find((item) => item.id === id);

const BELL = plugin("bell", { provides: ["ann.bell/v1"] }, `import { defineService } from "@fuyu/plugin-base/services";
const bellV1 = defineService("ann.bell/v1", { methods: { ring: true }, events: { rang: true } });
export function apply(ctx) {
  const provider = ctx.services.provide(bellV1, { ring: (params) => provider.emit("rang", params) });
}
`);

const EAR = plugin("ear", { inject: { required: ["ann.bell/v1"] }, activation: ["event:ann.bell/v1#rang"] }, `import { defineService } from "@fuyu/plugin-base/services";
const bellV1 = defineService("ann.bell/v1", { methods: { ring: true }, events: { rang: true } });
export const inject = ["ann.bell/v1"];
export function apply(ctx) {
  globalThis.earHeard ??= [];
  ctx.services.get(bellV1).on("rang", (data) => globalThis.earHeard.push(data));
}
`);

test("event: keeps a plugin asleep until the service sends that event, then starts it and hands it the event that woke it", async () => {
  globalThis.earHeard = undefined;
  const started = await host({ ...BELL, ...EAR }, ["bell", "ear"]);
  assert.equal(stateOf(started, "@ann/ear").state, "dormant");
  assert.deepEqual(stateOf(started, "@ann/ear").blocked.conditions, ["event:ann.bell/v1#rang"]);
  await started.serviceHub.invoke("ann.bell/v1", "ring", { n: 1 }, { plugin: "someone" });
  assert.ok(await until(() => globalThis.earHeard?.length === 1));
  assert.deepEqual(globalThis.earHeard, [{ n: 1 }]);
  assert.equal(stateOf(started, "@ann/ear").activatedBy, "event:ann.bell/v1#rang");
  await started.serviceHub.invoke("ann.bell/v1", "ring", { n: 2 }, { plugin: "someone" });
  assert.ok(await until(() => globalThis.earHeard.length === 2));
  assert.deepEqual(globalThis.earHeard, [{ n: 1 }, { n: 2 }], "once running it hears each later event once");
});

test("cron: starts a plugin only in a minute the expression names, in local time, and never runs a missed minute later", async () => {
  const files = {
    ...plugin("weekday", { activation: ["cron:30 9 * * 1-5"] }, "export function apply() {}\n"),
    ...plugin("missed", { activation: ["cron:0 8 * * *"] }, "export function apply() {}\n"),
  };
  const started = await host(files, ["weekday", "missed"]);
  const { activation } = started;
  assert.deepEqual(stateOf(started, "@ann/weekday").blocked.conditions, ["cron:30 9 * * 1-5"]);
  assert.deepEqual(await activation.tickCron(new Date(2026, 11, 7, 9, 29)), []);
  assert.deepEqual(await activation.tickCron(new Date(2026, 11, 12, 9, 30)), [], "Saturday is not a weekday");
  assert.deepEqual(await activation.tickCron(new Date(2026, 11, 7, 8, 5)), [], "a wake-up after 8:00 does not run the 8:00 slot it slept through");
  assert.equal(stateOf(started, "@ann/missed").state, "dormant");
  assert.deepEqual(await activation.tickCron(new Date(2026, 11, 7, 9, 30)), [["@ann/weekday", true]]);
  assert.deepEqual(await activation.tickCron(new Date(2026, 11, 7, 9, 30, 40)), [], "one minute is looked at once");
  assert.equal(stateOf(started, "@ann/weekday").activatedBy, "cron:30 9 * * 1-5");
  assert.ok(await until(() => stateOf(started, "@ann/weekday").state === "running"));
});

const LINK = plugin("link", { inject: { required: ["uri"] }, experimental: ["uri"], activation: ["uri:open"] }, `export const inject = ["uri"];
export function apply(ctx) {
  globalThis.linkHeard ??= [];
  ctx.uri.onOpen((event) => globalThis.linkHeard.push([event.path, event.query]));
}
`);

test("uri: starts the plugin for a link under its path and then hands it the link; other paths leave it asleep", async () => {
  globalThis.linkHeard = undefined;
  const started = await host({ ...LINK, ...plugin("off", {}, "export function apply() {}\n") }, ["link", "off"], ["off"]);
  const uris = started.pluginUris;
  assert.equal(stateOf(started, "@ann/link").state, "dormant");
  assert.deepEqual(await uris.handle({ url: "fuyu://plugin/ann/link/open/today?x=1", check: true }), { status: "ok", plugin: "@ann/link", displayName: { "zh-CN": "link", en: "link" }, path: "open/today" });
  assert.equal(stateOf(started, "@ann/link").state, "dormant", "a check starts nothing");
  assert.equal((await uris.handle({ url: "fuyu://plugin/ann/link/opener" })).status, "not-listening");
  assert.equal(stateOf(started, "@ann/link").state, "dormant", "opener is not under open/");
  const opened = await uris.handle({ url: "fuyu://plugin/ann/link/open/today?x=1" });
  assert.equal(opened.status, "delivered");
  assert.equal(opened.delivered, 1);
  assert.deepEqual(globalThis.linkHeard, [["open/today", { x: "1" }]]);
  assert.equal(stateOf(started, "@ann/link").activatedBy, "uri:open");
});

test("a link is refused when it is malformed or its plugin is not installed or is turned off", async () => {
  const started = await host({ ...LINK, ...plugin("off", {}, "export function apply() {}\n") }, ["link", "off"], ["off"]);
  const uris = started.pluginUris;
  assert.deepEqual(await uris.handle({ url: "fuyu://plugin/ann/missing/x" }), { status: "not-installed", plugin: "@ann/missing" });
  assert.equal((await uris.handle({ url: "fuyu://plugin/ann/off" })).status, "disabled");
  for (const url of ["fuyu://market/install/@ann/link", "fuyu://plugin/ann/link/Bad%20Path", `fuyu://plugin/ann/link/${"a".repeat(2100)}`, 7]) {
    assert.deepEqual(await uris.handle({ url }), { status: "bad-link" }, String(url).slice(0, 60));
  }
});
