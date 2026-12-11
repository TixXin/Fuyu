import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import WebSocket from "ws";
import { connectHost } from "@fuyu/plugin-base/client";
import { openWindowSocket, startHost } from "@fuyu/plugin-base/host";
import { PEER_WINDOW } from "@fuyu/plugin-base/protocol";
import { pluginConfigV1 } from "@fuyu/plugin-base/services";
import { PeerLink } from "../src/host/peer.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

const SCHEMA = JSON.stringify({ type: "object", properties: { mode: { type: "string", default: "fast" } } });
const LISTENER = `import { pluginConfigV1 } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  const heard = (globalThis.configHeard ??= []);
  ctx.services.get(pluginConfigV1).on("changed", (event) => heard.push([ctx.name ?? "", event.id, event.values.mode]));
}
`;

function manifest(name) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugin`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Demo" }, description: { "zh-CN": "示例", en: "Demo" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", config: "config.schema.json" },
  });
}

function plugin(name) {
  const host = LISTENER.replace('ctx.name ?? ""', JSON.stringify(name));
  return {
    [`data/packages/${name}/package.json`]: manifest(name),
    [`data/packages/${name}/icon.svg`]: "<svg/>",
    [`data/packages/${name}/config.schema.json`]: SCHEMA,
    [`data/packages/${name}/host.mjs`]: host,
  };
}

async function openHost(options = {}, source = "market") {
  globalThis.configHeard = [];
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/victim"\n  source: ${source}\n- id: "@ann/intruder"\n  source: ${source}\n`,
    ...plugin("@ann/victim"),
    ...plugin("@ann/intruder"),
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data"), ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.deepEqual(host.status().filter((entry) => entry.id.startsWith("@ann/")).map((entry) => entry.state), ["running", "running"]);
  return host;
}

const settings = { window: "settings" };
const subscribe = (host, window, plugin) => host.serviceHub.windowCall("service.on", { service: pluginConfigV1.name, event: "changed" }, window, plugin);

test("plugin-config/v1 changed reaches only the changed plugin and the host inside the main host", async () => {
  const host = await openHost();
  const kernelHeard = [];
  host.ctx.services.get(pluginConfigV1).on("changed", (event) => kernelHeard.push(event.id));

  await host.serviceHub.invoke(pluginConfigV1.name, "set", { id: "@ann/victim", values: { mode: "secret" } }, settings);
  assert.ok(await until(() => kernelHeard.length === 1));
  assert.deepEqual(globalThis.configHeard, [["@ann/victim", "@ann/victim", "secret"]]);
  assert.deepEqual(kernelHeard, ["@ann/victim"]);

  await host.serviceHub.invoke(pluginConfigV1.name, "set", { id: "@ann/intruder", values: { mode: "deep" } }, { window: "peer", plugin: "@ann/intruder" });
  assert.ok(await until(() => kernelHeard.length === 2));
  assert.deepEqual(globalThis.configHeard, [
    ["@ann/victim", "@ann/victim", "secret"],
    ["@ann/intruder", "@ann/intruder", "deep"],
  ]);
});

test("plugin-config/v1 changed goes to Fuyu's windows and the owner's windows, and to the restricted host only for the owner", async () => {
  const host = await openHost();
  const published = [];
  host.serviceHub.attachWindows({
    connected: () => ["settings", "plugin-window-1\0@ann/intruder", PEER_WINDOW],
    publish: (name, data, options) => published.push({ name, data, options: options ?? null }),
  });
  subscribe(host, "settings");
  subscribe(host, "plugin-window-1", "@ann/intruder");
  subscribe(host, PEER_WINDOW, "@ann/intruder");

  await host.serviceHub.invoke(pluginConfigV1.name, "set", { id: "@ann/victim", values: { mode: "secret" } }, settings);
  assert.deepEqual(published, [
    { name: "service", data: { service: pluginConfigV1.name, event: "changed", data: { id: "@ann/victim", values: { mode: "secret" } } }, options: { plugin: "@ann/victim" } },
  ]);

  published.length = 0;
  await host.serviceHub.invoke(pluginConfigV1.name, "set", { id: "@ann/intruder", values: { mode: "deep" } }, settings);
  const message = { service: pluginConfigV1.name, event: "changed", data: { id: "@ann/intruder", values: { mode: "deep" } } };
  assert.deepEqual(published, [
    { name: "service", data: message, options: { plugin: "@ann/intruder" } },
    { name: "service", data: { ...message, plugin: "@ann/intruder" }, options: { peer: true } },
  ]);
});

test("a socket event aimed at one plugin skips other plugins' windows and the restricted host", async () => {
  const ORIGIN = "tauri://localhost";
  const server = await openWindowSocket({ origins: [ORIGIN], snapshot: () => ({}), onCall: () => true, helloWithinMs: 300 });
  cleanup.push(() => server.close());
  const open = (url) => new WebSocket(url, { origin: ORIGIN });
  const heard = { settings: [], victim: [], intruder: [], peer: [] };
  const connect = (who, token) => {
    const connection = connectHost({ resolve: async () => ({ port: server.port, token }), window: who === "peer" ? PEER_WINDOW : who, open, onEvent: (name, data) => heard[who].push([name, data]) });
    cleanup.push(() => connection.close());
    return connection;
  };
  const connections = [
    connect("settings", server.token),
    connect("victim", server.issuePluginToken("@ann/victim")),
    connect("intruder", server.issuePluginToken("@ann/intruder")),
    connect("peer", server.issuePeerToken()),
  ];
  assert.ok(await until(() => connections.every((connection) => connection.state === "open")));

  server.publish("service", { id: "@ann/victim" }, { plugin: "@ann/victim" });
  server.publish("service", { id: "@ann/intruder", plugin: "@ann/intruder" }, { peer: true });
  assert.ok(await until(() => heard.settings.length === 1 && heard.victim.length === 1 && heard.peer.length === 1));
  assert.deepEqual(heard.settings, [["service", { id: "@ann/victim" }]]);
  assert.deepEqual(heard.victim, [["service", { id: "@ann/victim" }]]);
  assert.deepEqual(heard.intruder, []);
  assert.deepEqual(heard.peer, [["service", { id: "@ann/intruder", plugin: "@ann/intruder" }]]);
});

test("the restricted host hands an owned service event only to that plugin", async () => {
  const link = new PeerLink({ port: 1, token: "unused", host: null });
  link.call = async () => true;
  const host = await openHost({ tier: "restricted", remote: link }, "manual");
  link.host = host;
  const kernelHeard = [];
  host.ctx.services.get(pluginConfigV1).on("changed", (event) => kernelHeard.push(event.id));

  link.event("service", { service: pluginConfigV1.name, event: "changed", data: { id: "@ann/victim", values: { mode: "secret" } }, plugin: "@ann/victim" });
  assert.ok(await until(() => kernelHeard.length === 1));
  assert.deepEqual(globalThis.configHeard, [["@ann/victim", "@ann/victim", "secret"]]);
});
