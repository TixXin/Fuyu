import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { defineService } from "@fuyu/plugin-base/services";
import { startHost } from "@fuyu/plugin-base/host";
import { cleanup, eventually, launch } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const OFFICIAL = "@fuyu/slow";
const THIRD = "@ann/quick";
const SPINS = "@fuyu/spins";
const CALM = "@fuyu/calm";

const manifest = (id, app = {}) =>
  JSON.stringify({
    name: id,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${id.startsWith("@fuyu/") ? "TixXin" : "ann"}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", ...app },
  });

function pack(plugins) {
  const files = {
    "plugins.yml": config(plugins.map(({ id }) => ({ id: `"${id}"`, name: "./host.mjs", extra: `  source: market\n${id.startsWith("@fuyu/") ? "  official: true\n" : ""}` }))),
  };
  for (const { id, host, app } of plugins) {
    files[`packages/${id}/package.json`] = manifest(id, app);
    files[`packages/${id}/icon.svg`] = "<svg/>";
    files[`packages/${id}/host.mjs`] = host;
  }
  const space = workspace(files);
  cleanup.push(space.remove);
  return space.dir;
}

const waitsForFile = `import { existsSync } from "node:fs";
export async function apply(ctx) {
  while (!existsSync(new URL("./go", import.meta.url))) await new Promise((resolve) => setTimeout(resolve, 20));
}
`;

test("the host is ready while the official worker domain is still starting, and reports it once it is up", async () => {
  const dir = pack([
    { id: OFFICIAL, host: waitsForFile, app: { client: { island: "host.mjs" } } },
    { id: THIRD, host: "export function apply() {}\n" },
  ]);
  const host = launch(dir, ["--tier", "main"]);
  const clientPaths = [];
  host.onNotify((method, params) => method === "clients" && clientPaths.push(params.paths));
  const ready = await host.next((message) => message.method === "ready" || message.method === "fatal", 20_000);
  assert.equal(ready.method, "ready", JSON.stringify(ready));
  const states = Object.fromEntries(ready.params.plugins.map((plugin) => [plugin.id, plugin.state]));
  assert.equal(states[THIRD], "running", "third-party workers are still waited for");
  assert.equal(states[OFFICIAL], "loading");

  writeFileSync(join(dir, "packages", ...OFFICIAL.split("/"), "go"), "");
  await eventually(async () => (await host.call("status")).find((plugin) => plugin.id === OFFICIAL)?.state === "running", "the official plugin to run after ready");
  await eventually(() => clientPaths.at(-1)?.some((path) => path.includes(OFFICIAL)), "Rust to hear about the official plugin's window code");
});

const probe = (id) => `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("${id.slice(1).replace("/", ".")}/v1", { methods: { sync: true, later: true }, events: {} });
const spin = (ms) => {
  const end = performance.now() + ms;
  while (performance.now() < end);
};
export function apply(ctx) {
  ctx.services.provide(svc, {
    sync: ({ ms }) => (spin(ms), true),
    later: async ({ ms }) => {
      await new Promise((resolve) => setTimeout(resolve, 5));
      spin(ms);
      return true;
    },
  });
}
`;

test("the official worker names the plugin at every entry without async hooks, third-party workers still follow it across awaits", async () => {
  const dir = pack([CALM, THIRD].map((id) => ({ id, host: probe(id), app: { provides: [`${id.slice(1).replace("/", ".")}/v1`] } })));
  const host = await startHost({ dir, tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const seenDuring = async (id, method) => {
    const service = defineService(`${id.slice(1).replace("/", ".")}/v1`, { methods: { sync: true, later: true }, events: {} });
    const slot = [...host.workerPool.slots.values()].find((item) => item.assigned.has(id));
    const seen = new Set();
    let done = false;
    const call = host.serviceHub.invoke(service.name, method, { ms: 300 }, { plugin: "host" }).finally(() => (done = true));
    while (!done) {
      seen.add(host.workerPool.indexToPlugin.get(Atomics.load(slot.sharedView, 1)) ?? null);
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
    await call;
    return seen.has(id);
  };
  assert.equal(await seenDuring(CALM, "sync"), true, "an official plugin is named while its handler runs");
  assert.equal(await seenDuring(CALM, "later"), false, "the official worker keeps async hooks off");
  assert.equal(await seenDuring(THIRD, "sync"), true);
  assert.equal(await seenDuring(THIRD, "later"), true, "a third-party plugin is still named after an await");
});

test("an official plugin that spins after an await is still found and turned off alone", async () => {
  const dir = pack([
    { id: CALM, host: "export function apply() {}\n" },
    { id: SPINS, host: "export function apply(ctx) {\n  void new Promise((resolve) => setTimeout(resolve, 50)).then(() => {\n    while (true);\n  });\n}\n" },
  ]);
  const host = await startHost({ dir, tier: "main", memorySampling: false, workerPoolOptions: { heartbeatMs: 50, hangTimeoutMs: 600 } });
  cleanup.push(() => host.stop());
  const stateOf = (id) => host.status().find((plugin) => plugin.id === id);
  await eventually(() => stateOf(SPINS)?.state === "auto-disabled", "the spinning official plugin to be turned off", 40_000);
  assert.equal(stateOf(SPINS).blocked.by, "hang");
  await eventually(() => stateOf(CALM)?.state === "running", "the other official plugin to keep running", 20_000);
});
