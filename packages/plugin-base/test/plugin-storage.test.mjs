import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { pluginStorageV1 } from "@fuyu/plugin-base/services";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

const HOST = `export function apply(ctx) {
  const probe = (globalThis.storageProbe ??= {});
  probe[NAME] = { api: ctx.storage, changes: [] };
  ctx.storage.onChange((change) => probe[NAME].changes.push(change));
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
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Demo" }, description: { "zh-CN": "示例", en: "Demo" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs" },
  });
}

function plugin(name) {
  return {
    [`data/packages/${name}/package.json`]: manifest(name),
    [`data/packages/${name}/icon.svg`]: "<svg/>",
    [`data/packages/${name}/host.mjs`]: HOST.replaceAll("NAME", JSON.stringify(name)),
  };
}

async function openHost(extra = {}) {
  globalThis.storageProbe = {};
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/notes"\n  source: market\n- id: "@ann/other"\n  source: market\n`,
    ...plugin("@ann/notes"),
    ...plugin("@ann/other"),
    ...extra,
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data") });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => globalThis.storageProbe["@ann/notes"] && globalThis.storageProbe["@ann/other"]));
  return { host, dir: join(made.dir, "data") };
}

const settings = { window: "settings" };
const call = (host, method, params, caller = settings) => host.serviceHub.invoke(pluginStorageV1.name, method, params, caller);

test("ctx.storage keeps JSON values per plugin in data/<id>/storage.json and survives a restart", async () => {
  const { host, dir } = await openHost();
  const notes = globalThis.storageProbe["@ann/notes"].api;
  assert.equal(notes.get("theme"), undefined);
  await notes.set("theme", "dark");
  await notes.set("pinned", [1, 2, { at: "top" }]);
  assert.equal(notes.get("theme"), "dark");
  assert.deepEqual(notes.keys().sort(), ["pinned", "theme"]);
  const copy = notes.get("pinned");
  copy.push(3);
  assert.deepEqual(notes.get("pinned"), [1, 2, { at: "top" }]);
  assert.equal(await notes.delete("theme"), true);
  assert.equal(await notes.delete("theme"), false);
  assert.deepEqual(globalThis.storageProbe["@ann/other"].api.all(), {});

  const file = join(dir, "data", "@ann", "notes", "storage.json");
  assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { version: 1, values: { pinned: [1, 2, { at: "top" }] } });
  assert.deepEqual(globalThis.storageProbe["@ann/notes"].changes.map((change) => change.origin), ["plugin", "plugin", "plugin"]);

  await notes.clear();
  assert.equal(existsSync(file), false);
  await notes.set("count", 3);
  await host.stop();
  const again = await startHost({ dir });
  cleanup.push(() => again.stop());
  await again.settle();
  assert.ok(await until(() => globalThis.storageProbe["@ann/notes"]?.api !== notes));
  assert.equal(globalThis.storageProbe["@ann/notes"].api.get("count"), 3);
});

test("ctx.storage refuses values that are not JSON, bad keys and more than 32 KB, and keeps what it had", async () => {
  const { host } = await openHost();
  const notes = globalThis.storageProbe["@ann/notes"].api;
  await notes.set("kept", "yes");
  await assert.rejects(notes.set("when", new Date()), (error) => error.code === "bad-value");
  await assert.rejects(notes.set("n", Number.NaN), (error) => error.code === "bad-value");
  await assert.rejects(notes.set("", 1), (error) => error.code === "bad-key");
  await assert.rejects(notes.set("k".repeat(129), 1), (error) => error.code === "bad-key");
  await assert.rejects(notes.set("blob", "a".repeat(33 * 1024)), (error) => error.code === "too-large");
  await assert.rejects(call(host, "replace", { id: "@ann/notes", values: { blob: "a".repeat(33 * 1024) } }), (error) => error.code === "too-large");
  assert.deepEqual(notes.all(), { kept: "yes" });
});

test("plugin-storage/v1 lists every plugin's storage for Fuyu's windows and replace reaches the plugin as a sync change", async () => {
  const { host } = await openHost({
    "data/data/@gone/away/storage.json": JSON.stringify({ version: 1, values: { left: true } }),
    "data/data/@ann/broken/storage.json": "{not json",
  });
  await globalThis.storageProbe["@ann/notes"].api.set("theme", "dark");
  assert.deepEqual((await call(host, "list", {})).items, [
    { id: "@ann/notes", values: { theme: "dark" } },
    { id: "@gone/away", values: { left: true } },
  ]);

  const heard = [];
  host.ctx.services.get(pluginStorageV1).on("changed", (event) => heard.push(event));
  const answer = await call(host, "replace", { id: "@ann/notes", values: { theme: "light", size: 2 } });
  assert.deepEqual(answer, { id: "@ann/notes", values: { size: 2, theme: "light" } });
  assert.equal(globalThis.storageProbe["@ann/notes"].api.get("theme"), "light");
  assert.deepEqual(globalThis.storageProbe["@ann/notes"].changes.at(-1), { values: { size: 2, theme: "light" }, origin: "sync" });
  assert.ok(await until(() => heard.length === 1));
  assert.deepEqual(heard, [{ id: "@ann/notes", origin: "sync" }]);

  const before = globalThis.storageProbe["@ann/notes"].changes.length;
  await call(host, "replace", { id: "@ann/notes", values: { size: 2, theme: "light" } });
  assert.equal(globalThis.storageProbe["@ann/notes"].changes.length, before);
});

test("a plugin reaches only its own storage through plugin-storage/v1", async () => {
  const { host } = await openHost();
  await globalThis.storageProbe["@ann/notes"].api.set("theme", "dark");
  const intruder = { window: "peer", plugin: "@ann/other" };
  await assert.rejects(call(host, "get", { id: "@ann/notes" }, intruder), (error) => error.code === "forbidden");
  await assert.rejects(call(host, "list", {}, intruder), (error) => error.code === "forbidden");
  await assert.rejects(call(host, "replace", { id: "@ann/other", values: {} }, intruder), (error) => error.code === "forbidden");
  assert.deepEqual(await call(host, "get", { id: "@ann/other" }, intruder), { id: "@ann/other", values: {} });
  assert.deepEqual(globalThis.storageProbe["@ann/notes"].api.all(), { theme: "dark" });
});

test("ctx.storage schemaVersion persists across restart and guards replace against old-device downgrade", async () => {
  const { host, dir } = await openHost();
  const notes = globalThis.storageProbe["@ann/notes"].api;
  assert.equal(notes.getSchemaVersion(), 0);
  await notes.set("items", ["a", "b"]);
  assert.equal(await notes.setSchemaVersion(2), 2);
  assert.equal(notes.getSchemaVersion(), 2);
  await assert.rejects(notes.setSchemaVersion(-1), (error) => error.code === "bad-params");
  await assert.rejects(notes.setSchemaVersion(1.5), (error) => error.code === "bad-params");

  const file = join(dir, "data", "@ann", "notes", "storage.json");
  assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { version: 1, schemaVersion: 2, values: { items: ["a", "b"] } });

  const changesBefore = globalThis.storageProbe["@ann/notes"].changes.length;
  const rejectedLegacy = await call(host, "replace", { id: "@ann/notes", values: { old: true } });
  assert.deepEqual(rejectedLegacy, {
    id: "@ann/notes",
    values: { items: ["a", "b"] },
    schemaVersion: 2,
    rejected: true,
    reason: "schema-version-downgrade",
  });
  const rejectedLower = await call(host, "replace", { id: "@ann/notes", values: { old: true }, schemaVersion: 1 });
  assert.equal(rejectedLower.rejected, true);
  assert.equal(rejectedLower.reason, "schema-version-downgrade");
  assert.deepEqual(notes.all(), { items: ["a", "b"] });
  assert.equal(globalThis.storageProbe["@ann/notes"].changes.length, changesBefore);

  const acceptedSame = await call(host, "replace", { id: "@ann/notes", values: { items: ["c"] }, schemaVersion: 2 });
  assert.deepEqual(acceptedSame, { id: "@ann/notes", values: { items: ["c"] }, schemaVersion: 2 });
  assert.deepEqual(notes.all(), { items: ["c"] });

  const acceptedHigher = await call(host, "replace", { id: "@ann/notes", values: { items: ["d"], v3: true }, schemaVersion: 3 });
  assert.deepEqual(acceptedHigher, { id: "@ann/notes", values: { items: ["d"], v3: true }, schemaVersion: 3 });
  assert.equal(notes.getSchemaVersion(), 3);

  const forced = await call(host, "replace", { id: "@ann/notes", values: { rolledBack: true }, schemaVersion: 1, force: true });
  assert.deepEqual(forced, { id: "@ann/notes", values: { rolledBack: true }, schemaVersion: 1 });
  assert.equal(notes.getSchemaVersion(), 1);

  await notes.clear();
  assert.equal(notes.getSchemaVersion(), 1);
  assert.equal(existsSync(file), true);
  await host.stop();

  const again = await startHost({ dir });
  cleanup.push(() => again.stop());
  await again.settle();
  assert.ok(await until(() => globalThis.storageProbe["@ann/notes"]?.api !== notes));
  assert.equal(globalThis.storageProbe["@ann/notes"].api.getSchemaVersion(), 1);
  assert.deepEqual(await call(again, "get", { id: "@ann/notes" }), { id: "@ann/notes", values: {}, schemaVersion: 1 });
});
