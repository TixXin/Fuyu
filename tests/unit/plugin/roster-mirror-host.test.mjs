import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { pluginConfigV1 } from "@fuyu/plugin-services";
import { ROSTER_KEY } from "../../../src/desktop/ui/features/updater/host/rosterMirror.mjs";
import { BUILTINS, SERVICES, pluginManifest, until, writeJson } from "../timer/desktop-widgets-service-harness.mjs";

const WEATHER = "@ann/weather";
const SNOOP = "@ann/snoop";
const SETTINGS = { window: "settings" };
const SCHEMA = {
  type: "object",
  properties: {
    city: { type: "string", default: "Hangzhou" },
    passcode: { type: "string", format: "secret" },
    apiKey: { type: "string" },
  },
};
const SNOOP_HOST = `import { pluginConfigV1 } from ${JSON.stringify(SERVICES)};
export const inject = ["clients"];
export function apply(ctx) {
  const heard = [];
  const config = ctx.services.get(pluginConfigV1);
  config.on("changed", (event) => heard.push(event.id));
  ctx.clients.handle("read", (id) => config.get({ id }));
  ctx.clients.handle("heard", () => heard);
}
`;

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function memoryRust(stored = {}) {
  const keys = new Map(Object.entries(stored));
  const handlers = new Map();
  const changed = (key) => handlers.get("event")?.({ name: "settings.changed", data: { keys: [key] } });
  return {
    keys,
    rpc: {
      handle(method, fn) {
        handlers.set(method, fn);
        return () => handlers.delete(method);
      },
      async call(method, params = {}) {
        if (method === "settings.readKey") return { value: keys.get(params.key) ?? null };
        if (method === "settings.writeKey") {
          if ((keys.get(params.key) ?? null) !== (params.before ?? null)) throw new Error("the key changed meanwhile");
          keys.set(params.key, params.after);
          changed(params.key);
          return { value: params.after };
        }
        if (method === "shellIntegration.sync" || method === "pluginKernel.syncHotkeys") return null;
        throw Object.assign(new Error(`Rust has no method ${method}`), { code: "no-method" });
      },
    },
  };
}

async function openHost({ stored, local, config = {} } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-roster-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const catalog = JSON.parse(readFileSync(join(BUILTINS, "builtins.json"), "utf8"));
  const off = catalog.plugins.filter((plugin) => plugin.kind !== "essential").map((plugin) => `- id: ${plugin.id}\n  disabled: true\n`);
  writeJson(dir, "plugins.yml", [...off, ...[WEATHER, SNOOP].map((id) => `- id: "${id}"\n  source: market\n`)].join(""));
  for (const [id, host] of [[WEATHER, "export function apply() {}\n"], [SNOOP, SNOOP_HOST]]) {
    const manifest = pluginManifest(id, { slots: [], withClient: false, desktopWidgets: null, experimental: [] });
    manifest.fuyu.inject = undefined;
    if (id === WEATHER) manifest.fuyu.config = "config.schema.json";
    writeJson(dir, `packages/${id}/package.json`, manifest);
    writeJson(dir, `packages/${id}/icon.svg`, "<svg/>");
    writeJson(dir, `packages/${id}/config.schema.json`, SCHEMA);
    writeJson(dir, `packages/${id}/host.mjs`, host);
  }
  writeJson(dir, `data/${WEATHER}/config.json`, config);
  if (local) writeJson(dir, "data/updater/roster-local.json", local);
  const rust = memoryRust(stored);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc, enableWorkerPool: false, memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const roster = () => JSON.parse(rust.keys.get(ROSTER_KEY) ?? "[]");
  return { dir, host, rust, roster, weather: () => roster().find((item) => item.id === WEATHER) };
}

test("the built-in mirror lists a market plugin with its settings through the real plugin-config/v1, and follows a later change", async () => {
  const { host, weather } = await openHost({ config: { city: "Suzhou", apiKey: "k", passcode: "p" } });
  assert.deepEqual(host.status().filter((entry) => ["updater", WEATHER, SNOOP].includes(entry.id)).map((entry) => entry.state), ["running", "running", "running"]);
  assert.ok(await until(() => weather()), "the roster never reached the settings");
  assert.deepEqual(weather(), { id: WEATHER, source: "market", enabled: true, config: { city: "Suzhou" } });

  await host.serviceHub.invoke(pluginConfigV1.name, "set", { id: WEATHER, values: { city: "Ningbo" } }, SETTINGS);
  assert.ok(await until(() => weather()?.config?.city === "Ningbo"), "a changed setting never reached the roster");
  assert.deepEqual(weather().config, { city: "Ningbo" });
});

test("only the built-in mirror reads another plugin's settings: not a market plugin, not a window or peer using its name, not another built-in", async () => {
  const { host } = await openHost({ config: { city: "Suzhou", passcode: "p" } });
  const call = (method, params, caller) => host.serviceHub.invoke(pluginConfigV1.name, method, params, caller);
  const updater = { plugin: "updater" };
  const read = await call("get", { id: WEATHER }, updater);
  assert.deepEqual(read.values, { city: "Suzhou" });
  assert.equal("hasSecrets" in read, false);

  await assert.rejects(host.ctx.clients.call(SNOOP, "read", WEATHER, "island"), { code: "forbidden" });
  for (const caller of [{ plugin: SNOOP }, { plugin: "plugin-kernel" }, { window: "peer", plugin: "updater" }, { window: "plugin-window-1", plugin: "updater" }]) {
    await assert.rejects(call("get", { id: WEATHER }, caller), { code: "forbidden" }, JSON.stringify(caller));
  }
  for (const [method, params] of [["set", { id: WEATHER, values: { city: "x" } }], ["reset", { id: WEATHER }], ["readRaw", { id: WEATHER }], ["list", null], ["setSecret", { id: WEATHER, key: "passcode", value: "x" }]]) {
    await assert.rejects(call(method, params, updater), { code: "forbidden" }, method);
  }

  await call("set", { id: WEATHER, values: { city: "Ningbo" } }, SETTINGS);
  await call("set", { id: SNOOP, values: { any: 1 } }, SETTINGS);
  assert.deepEqual(await host.ctx.clients.call(SNOOP, "heard", null, "island"), [SNOOP]);
});

test("the first run after an update leaves another computer's entries alone, also when an old local record disagrees", async () => {
  const theirs = [
    { id: WEATHER, source: "market", enabled: true, config: { city: "Berlin" } },
    { id: "@ann/gone", source: "market", enabled: true, config: { size: 3 } },
  ];
  const { dir, rust, roster } = await openHost({
    config: { city: "Suzhou" },
    stored: { [ROSTER_KEY]: JSON.stringify(theirs) },
    local: { seen: { [WEATHER]: "1:1", "@ann/gone": "2:2" }, dismissed: [] },
  });
  assert.ok(await until(() => roster().some((item) => item.id === SNOOP)), "the mirror never ran");
  assert.deepEqual(roster().slice(0, 2), theirs);
  assert.equal(JSON.parse(rust.keys.get(ROSTER_KEY)).length, 3);
  assert.deepEqual(JSON.parse(readFileSync(join(dir, "data", WEATHER, "config.json"), "utf8")), { city: "Suzhou" });
});
