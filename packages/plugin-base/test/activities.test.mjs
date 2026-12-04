import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { displayNameOf, endBody, startBody } from "../src/app/activities.mjs";
import { connect } from "../src/host/rpc.mjs";
import { SOURCE } from "../src/host/sources.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const answers = new Map();
  let next = 0;
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.method === undefined) {
      answers.get(message.id)?.(message);
      return;
    }
    if (!message.method.startsWith("pluginKernel.activity")) return;
    seen.push([message.method, message.params]);
    if (message.params?.id === "gone") return write({ id: message.id, error: { code: "not-found", message: "Activity not found." } });
    if (message.params?.activity?.progress === 2) return write({ id: message.id, error: { code: "bad-params", message: "\"progress\" must be a number from 0 to 1, or null." } });
    write({ id: message.id, result: { ok: message.method } });
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  const call = (method, params) =>
    new Promise((resolve) => {
      const id = `rust-${++next}`;
      answers.set(id, resolve);
      write({ id, method, params });
    });
  return { rpc, seen, call };
}

const plugin = (name) =>
  [`export const name = "${name}";`, 'export const inject = ["activities"];', "export function apply(ctx) {", `  globalThis.activityProbes = { ...globalThis.activityProbes, ${name}: ctx };`, "}"].join("\n");

async function hostWithTwoPlugins() {
  globalThis.activityProbes = {};
  const rust = fakeRust();
  const made = workspace({
    "data/plugins.yml": "- id: alpha\n  name: ./alpha.mjs\n- id: beta\n  name: ./beta.mjs\n",
    "data/alpha.mjs": plugin("alpha"),
    "data/beta.mjs": plugin("beta"),
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data"), rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, rust, alpha: globalThis.activityProbes.alpha, beta: globalThis.activityProbes.beta };
}

test("a plugin's activities go to Rust under its own id, shaped for start and end", async () => {
  const { rust, alpha } = await hostWithTwoPlugins();
  const activities = alpha.activities;
  assert.deepEqual(await activities.start("build", { title: "Build", progress: 0.2, buttons: [{ id: "stop", label: "Stop" }] }), { ok: "pluginKernel.activityPut" });
  await activities.update("build", { progress: 0.6 });
  await activities.end("build");
  await activities.end("deploy", { state: "failed", body: "3 tests failed" });
  await activities.list();
  await activities.remove("build");
  assert.deepEqual(await activities.remove("gone"), { removed: false });
  await assert.rejects(activities.update("build", { progress: 2 }), { code: "bad-params", message: /progress/ });
  await assert.rejects(activities.start("build", { progress: 0.1 }), { code: "bad-params", message: /title/ });
  await assert.rejects(activities.end("build", { state: "running" }), { code: "bad-params" });
  await assert.rejects(activities.start("", { title: "Build" }), { code: "bad-params" });
  assert.deepEqual(rust.seen.slice(0, 7), [
    ["pluginKernel.activityPut", { plugin: "alpha", id: "build", activity: { title: "Build", progress: 0.2, buttons: [{ id: "stop", label: "Stop" }] } }],
    ["pluginKernel.activityPut", { plugin: "alpha", id: "build", activity: { progress: 0.6 } }],
    ["pluginKernel.activityPut", { plugin: "alpha", id: "build", activity: { state: "success", buttons: [], progress: 1 } }],
    ["pluginKernel.activityPut", { plugin: "alpha", id: "deploy", activity: { state: "failed", body: "3 tests failed", buttons: [] } }],
    ["pluginKernel.activityList", { plugin: "alpha" }],
    ["pluginKernel.activityRemove", { plugin: "alpha", id: "build" }],
    ["pluginKernel.activityRemove", { plugin: "alpha", id: "gone" }],
  ]);
});

test("a button press reaches only the plugin that owns the activity", async () => {
  const { rust, alpha, beta } = await hostWithTwoPlugins();
  const heard = [];
  alpha.activities.onPress((event) => heard.push(["alpha", event]));
  beta.activities.onPress((event) => heard.push(["beta", event]));
  const answer = await rust.call("activityPressed", { plugin: "alpha", id: "build", button: "stop" });
  assert.equal(answer.result, true);
  assert.deepEqual(heard, [["alpha", { id: "build", button: "stop" }]]);
  assert.equal((await rust.call("activityPressed", { plugin: "gamma", id: "build", button: "stop" })).result, false);
  assert.equal((await rust.call("activityPressed", { plugin: "alpha" })).result, false);
});

test("when a plugin stops, Rust is told to take its activities off the island", async () => {
  const { host, rust, alpha } = await hostWithTwoPlugins();
  await alpha.activities.start("build", { title: "Build" });
  const unheard = [];
  alpha.activities.onPress((event) => unheard.push(event));
  await host.stop();
  await until(() => rust.seen.some(([method, params]) => method === "pluginKernel.activityClear" && params.plugin === "alpha"));
  assert.ok(!rust.seen.some(([method, params]) => method === "pluginKernel.activityClear" && params.plugin === "beta"), "beta never used activities");
});

test("activity and tool names follow the app's interface language, not the host process locale", async () => {
  globalThis.activityProbes = {};
  const rust = fakeRust();
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/probe"\n  source: market\n',
    "data/packages/@ann/probe/package.json": JSON.stringify({
      name: "@ann/probe",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/plugin",
      engines: { fuyu: ">=0.5.0" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "实测探针", en: "Probe" },
        description: { "zh-CN": "探针", en: "A probe" },
        icon: "icon.svg",
        categories: ["utilities"],
        host: "host.mjs",
        inject: { required: ["activities", "mcp"] },
      },
    }),
    "data/packages/@ann/probe/icon.svg": "<svg/>",
    "data/packages/@ann/probe/host.mjs": [
      'export const name = "probe";',
      'export const inject = ["activities", "mcp"];',
      "export function apply(ctx) {",
      '  ctx.mcp.tool("ping", { description: "Ping." }, () => "pong");',
      "  globalThis.activityProbes = { ...globalThis.activityProbes, probe: ctx };",
      "}",
    ].join("\n"),
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data"), rpc: rust.rpc, locale: "zh-CN" });
  cleanup.push(() => host.stop());
  await host.settle();
  const probe = globalThis.activityProbes.probe;
  const started = () => rust.seen.filter(([method, params]) => method === "pluginKernel.activityPut" && params.activity.title).map(([, params]) => params.activity.name);
  const toolNames = async () => (await rust.call("mcpToolsList", {})).result.tools.map((tool) => tool.pluginName);

  await probe.activities.start("sync", { title: "Sync" });
  assert.deepEqual(started(), ["实测探针"]);
  assert.deepEqual(await toolNames(), ["实测探针"]);

  host.locale.set("en");
  await probe.activities.start("sync", { title: "Sync again" });
  assert.deepEqual(started(), ["实测探针", "Probe"], "an activity started after the switch takes the new language; the earlier one keeps its name");
  assert.deepEqual(await toolNames(), ["Probe"]);
});

test("start fills in the plugin's display name in the chosen language unless a name is given", () => {
  const caller = (displayName) => ({ fiber: { parent: { [Symbol.for("cordis.entry")]: { options: { id: "weather", [SOURCE]: { displayName } } } } } });
  assert.equal(displayNameOf(caller({ "zh-CN": "天气", en: "Weather" }), true), "天气");
  assert.equal(displayNameOf(caller({ "zh-CN": "天气", en: "Weather" }), false), "Weather");
  assert.equal(displayNameOf(caller("Weather")), "Weather");
  assert.equal(displayNameOf(caller(null)), null);
  assert.deepEqual(startBody({ title: "Rain at 3" }, "Weather"), { title: "Rain at 3", name: "Weather" });
  assert.deepEqual(startBody({ title: "Rain at 3", name: "Sky" }, "Weather"), { title: "Rain at 3", name: "Sky" });
  assert.deepEqual(endBody({ progress: 0.5 }), { progress: 0.5, state: "success", buttons: [] });
});
