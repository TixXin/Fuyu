import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { CONFIG_FILE, PLUGIN_META_FILE, startHost } from "@fuyu/plugin-base/host";
import { pluginConfigV1 } from "@fuyu/plugin-base/services";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function manifest(name, version, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name,
    version,
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugin`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "升版示例", en: "Upgrade Demo" },
      description: { "zh-CN": "示例描述", en: "Demo description" },
      icon: "icon.svg",
      categories: ["utilities"],
      ...app,
    },
  });
}

test("plugin-config/v1 set preserves legacy keys, exposes readRaw and ignoredKeys, and supports explicit cleanup", async () => {
  const schemaV2 = {
    type: "object",
    properties: {
      unit: { type: "string", enum: ["c", "f"], default: "c" },
      locations: { type: "array", items: { type: "string" }, default: ["Beijing"] },
      refreshMin: { type: "integer", minimum: 1, default: 15 },
    },
  };
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/weather"\n  source: market\n',
    "data/packages/@ann/weather/package.json": manifest("@ann/weather", "2.0.0", {
      host: "host.mjs",
      config: "config.schema.json",
    }),
    "data/packages/@ann/weather/icon.svg": "<svg/>",
    "data/packages/@ann/weather/config.schema.json": JSON.stringify(schemaV2),
    "data/packages/@ann/weather/host.mjs": [
      "export function apply(ctx) {",
      "  globalThis.weatherCfg = ctx.config;",
      "}",
    ].join("\n"),
    "data/data/@ann/weather/config.json": JSON.stringify({
      city: "Shanghai",
      refreshMin: "not-a-number",
      unit: "f",
    }),
  });
  cleanup.push(made.remove);

  const dir = join(made.dir, "data");
  const host = await startHost({ dir });
  cleanup.push(() => host.stop());
  await host.settle();

  const cfgService = host.ctx.services.get(pluginConfigV1);
  const initial = await cfgService.get({ id: "@ann/weather" });
  assert.deepEqual(initial.values, { unit: "f", locations: ["Beijing"], refreshMin: 15 });
  assert.deepEqual(initial.ignoredKeys.sort(), ["city", "refreshMin"]);

  const afterOtherSet = await cfgService.set({ id: "@ann/weather", values: { unit: "c" } });
  assert.deepEqual(afterOtherSet.values, { unit: "c", locations: ["Beijing"], refreshMin: 15 });
  assert.deepEqual(afterOtherSet.ignoredKeys.sort(), ["city", "refreshMin"]);

  const configFile = join(dir, "data", "@ann", "weather", CONFIG_FILE);
  assert.deepEqual(JSON.parse(readFileSync(configFile, "utf8")), {
    city: "Shanghai",
    refreshMin: "not-a-number",
    unit: "c",
  });

  const rawViaCtx = globalThis.weatherCfg.readRaw();
  assert.deepEqual(rawViaCtx.raw, { city: "Shanghai", refreshMin: "not-a-number", unit: "c" });
  assert.deepEqual(rawViaCtx.ignoredKeys.sort(), ["city", "refreshMin"]);

  const migrated = await globalThis.weatherCfg.set(
    { locations: [rawViaCtx.raw.city], refreshMin: 30 },
    { clearKeys: ["city"] },
  );
  assert.deepEqual(migrated, { unit: "c", locations: ["Shanghai"], refreshMin: 30 });
  assert.deepEqual(JSON.parse(readFileSync(configFile, "utf8")), {
    unit: "c",
    locations: ["Shanghai"],
    refreshMin: 30,
  });

  const cleanEntry = await cfgService.get({ id: "@ann/weather" });
  assert.equal(cleanEntry.ignoredKeys, undefined);

  await globalThis.weatherCfg.set({ locations: undefined });
  assert.deepEqual(JSON.parse(readFileSync(configFile, "utf8")), { unit: "c", refreshMin: 30 });
});

test("onUpgrade skips fresh install and same-version restart, and runs once before apply on version upgrade", async () => {
  globalThis.upgradeTrace = [];
  const schemaV1 = {
    type: "object",
    properties: {
      city: { type: "string", default: "Beijing" },
    },
  };
  const schemaV2 = {
    type: "object",
    properties: {
      locations: { type: "array", items: { type: "string" }, default: ["Beijing"] },
    },
  };
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/migrator"\n  source: market\n',
    "data/packages/@ann/migrator/package.json": manifest("@ann/migrator", "1.0.0", {
      host: "host.mjs",
      config: "config.schema.json",
    }),
    "data/packages/@ann/migrator/icon.svg": "<svg/>",
    "data/packages/@ann/migrator/config.schema.json": JSON.stringify(schemaV1),
    "data/packages/@ann/migrator/host.mjs": [
      "export async function onUpgrade(_ctx, info) {",
      '  globalThis.upgradeTrace.push({ phase: "upgrade-v1", from: info.fromVersion, to: info.toVersion });',
      "}",
      "export function apply(ctx) {",
      '  globalThis.upgradeTrace.push({ phase: "apply-v1", config: ctx.config.get() });',
      "  globalThis.migratorCtx = ctx;",
      "}",
    ].join("\n"),
  });
  cleanup.push(made.remove);

  const dir = join(made.dir, "data");
  const metaFile = join(dir, PLUGIN_META_FILE);

  const host1 = await startHost({ dir });
  cleanup.push(() => host1.stop());
  await host1.settle();
  assert.deepEqual(globalThis.upgradeTrace, [{ phase: "apply-v1", config: { city: "Beijing" } }]);
  assert.equal(JSON.parse(readFileSync(metaFile, "utf8")).plugins["@ann/migrator"].lastRunVersion, "1.0.0");

  await globalThis.migratorCtx.config.set({ city: "Hangzhou" });
  await globalThis.migratorCtx.storage.set("legacyNotes", "hello");
  await host1.stop();

  globalThis.upgradeTrace = [];
  const host2 = await startHost({ dir });
  cleanup.push(() => host2.stop());
  await host2.settle();
  assert.deepEqual(globalThis.upgradeTrace, [{ phase: "apply-v1", config: { city: "Hangzhou" } }]);
  await host2.stop();

  const pkgDir = join(dir, "packages", "@ann", "migrator");
  writeFileSync(join(pkgDir, "package.json"), manifest("@ann/migrator", "2.0.0", { host: "host.mjs", config: "config.schema.json" }));
  writeFileSync(join(pkgDir, "config.schema.json"), JSON.stringify(schemaV2));
  writeFileSync(
    join(pkgDir, "host.mjs"),
    [
      "export async function onUpgrade(ctx, info) {",
      '  globalThis.upgradeTrace.push({ phase: "upgrade-v2", from: info.fromVersion, to: info.toVersion, rawConfig: info.rawConfig, ignoredKeys: info.ignoredKeys });',
      '  if (typeof info.rawConfig.city === "string") {',
      '    await ctx.config.set({ locations: [info.rawConfig.city] }, { clearKeys: ["city"] });',
      "  }",
      '  const oldNote = info.storage.get("legacyNotes");',
      '  if (typeof oldNote === "string") {',
      '    await info.storage.set("notesV2", [oldNote]);',
      '    await info.storage.delete("legacyNotes");',
      "  }",
      "  await info.storage.setSchemaVersion(2);",
      "}",
      "export function apply(ctx) {",
      '  globalThis.upgradeTrace.push({ phase: "apply-v2", config: ctx.config.get(), storage: ctx.storage.all(), schemaVersion: ctx.storage.getSchemaVersion() });',
      "}",
    ].join("\n"),
  );

  globalThis.upgradeTrace = [];
  const host3 = await startHost({ dir });
  cleanup.push(() => host3.stop());
  await host3.settle();
  assert.deepEqual(globalThis.upgradeTrace, [
    {
      phase: "upgrade-v2",
      from: "1.0.0",
      to: "2.0.0",
      rawConfig: { city: "Hangzhou" },
      ignoredKeys: ["city"],
    },
    {
      phase: "apply-v2",
      config: { locations: ["Hangzhou"] },
      storage: { notesV2: ["hello"] },
      schemaVersion: 2,
    },
  ]);
  assert.equal(JSON.parse(readFileSync(metaFile, "utf8")).plugins["@ann/migrator"].lastRunVersion, "2.0.0");
  await host3.stop();

  globalThis.upgradeTrace = [];
  const host4 = await startHost({ dir });
  cleanup.push(() => host4.stop());
  await host4.settle();
  assert.deepEqual(globalThis.upgradeTrace, [
    {
      phase: "apply-v2",
      config: { locations: ["Hangzhou"] },
      storage: { notesV2: ["hello"] },
      schemaVersion: 2,
    },
  ]);
});

test("onUpgrade supports default export object and preserves lastRunVersion on failure or timeout", async () => {
  globalThis.defaultUpgradeRuns = [];
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/def"\n  source: market\n- id: "@ann/slow"\n  source: market\n',
    "data/packages/@ann/def/package.json": manifest("@ann/def", "2.0.0", { host: "host.mjs" }),
    "data/packages/@ann/def/icon.svg": "<svg/>",
    "data/packages/@ann/def/host.mjs": [
      "export default {",
      "  async onUpgrade(_ctx, info) {",
      '    globalThis.defaultUpgradeRuns.push(`up:${info.fromVersion}->${info.toVersion}`);',
      "  },",
      "  apply() {",
      '    globalThis.defaultUpgradeRuns.push("apply");',
      "  },",
      "};",
    ].join("\n"),
    "data/plugin-versions.json": JSON.stringify({
      version: 1,
      plugins: {
        "@ann/def": { lastRunVersion: "1.0.0" },
        "@ann/slow": { lastRunVersion: "1.0.0" },
      },
    }),
    "data/packages/@ann/slow/package.json": manifest("@ann/slow", "2.0.0", { host: "host.mjs" }),
    "data/packages/@ann/slow/icon.svg": "<svg/>",
    "data/packages/@ann/slow/host.mjs": [
      "export async function onUpgrade() {",
      "  await new Promise(() => {});",
      "}",
      "export function apply() {",
      "  globalThis.slowApplied = true;",
      "}",
    ].join("\n"),
  });
  cleanup.push(made.remove);

  globalThis.slowApplied = false;
  const dir = join(made.dir, "data");
  const metaFile = join(dir, PLUGIN_META_FILE);
  const host = await startHost({ dir, upgradeTimeoutMs: 60 });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.deepEqual(globalThis.defaultUpgradeRuns, ["up:1.0.0->2.0.0", "apply"]);
  assert.equal(JSON.parse(readFileSync(metaFile, "utf8")).plugins["@ann/def"].lastRunVersion, "2.0.0");

  assert.ok(await until(() => host.status().find((item) => item.id === "@ann/slow")?.state === "failed"));
  assert.equal(globalThis.slowApplied, false);
  assert.equal(JSON.parse(readFileSync(metaFile, "utf8")).plugins["@ann/slow"].lastRunVersion, "1.0.0");
});
