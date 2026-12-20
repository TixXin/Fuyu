import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { marketV1 } from "@fuyu/plugin-services";
import { generateSigningKey, packFiles, sha256Hex, signPackage } from "../../../packages/plugin-manifest/src/index.mjs";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { planOfflinePackageBatch } from "../../../src/desktop/ui/features/updater/host/marketDependencies.mjs";
import { readYmlEntries } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";

const NOW = Date.parse("2026-12-20T12:00:00Z");

function makePluginZip({ name, version = "1.0.0", requires = {}, official = false }) {
  const [scope, shortName] = name.slice(1).split("/");
  const pkg = {
    name,
    version,
    type: "module",
    license: "MIT",
    repository: official ? "https://github.com/TixXin/fuyu" : `https://github.com/${scope}/${shortName}`,
    engines: { fuyu: ">=0.3.10" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "离线测试包", en: "Offline test package" },
      categories: ["utilities"],
      icon: "assets/icon.svg",
      platforms: ["windows", "macos"],
      host: "dist/host.js",
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
      requires,
      inject: { required: [], optional: [] },
      commands: [],
      builtWith: "2.0.0",
    },
  };
  const { zip } = packFiles([
    { path: "package.json", data: `${JSON.stringify(pkg, null, 2)}\n` },
    { path: "assets/icon.svg", data: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n" },
    { path: "dist/host.js", data: `export const name = ${JSON.stringify(name)};\nexport function apply() {}\n` },
  ]);
  return { zip, sha256: sha256Hex(zip), pkg };
}

function makeSignedOfficialZip(marketKey, opts) {
  const raw = makePluginZip({ ...opts, official: true });
  const signed = signPackage(raw.zip, "market", marketKey.privateKey);
  return { zip: signed, sha256: sha256Hex(signed) };
}

function createOfflineService(root, marketKey) {
  const dataDir = join(root, "data", "updater");
  const pluginsDir = join(root, "plugins");
  mkdirSync(dataDir, { recursive: true });
  mkdirSync(pluginsDir, { recursive: true });
  const trust = {
    index: [{ keyId: marketKey.keyId, publicKey: marketKey.publicKey }],
    package: [{ keyId: marketKey.keyId, publicKey: marketKey.publicKey }],
    revocation: [],
  };
  const service = createMarketService({
    dataDir,
    pluginsDir,
    appVersion: "0.3.19",
    platform: "macos",
    trust,
    now: () => NOW,
    fetchImpl: async () => {
      throw new Error("offline: network disabled");
    },
  });
  return { dataDir, pluginsDir, service };
}

test("planOfflinePackageBatch orders dependencies topologically and reports missing, version-mismatch, blocked, duplicate, and cyclic entries", () => {
  const installed = new Map([["@fuyu/installed-old", { id: "@fuyu/installed-old", version: "0.9.0", enabled: true }]]);
  const plan = planOfflinePackageBatch([
    { index: 0, ok: true, id: "@someone/app", version: "1.0.0", requires: { "@fuyu/base": "^1.0.0", "@fuyu/installed-old": "^1.0.0", "@fuyu/missing": "^2.0.0" }, signature: { blocked: false } },
    { index: 1, ok: true, id: "@fuyu/base", version: "1.2.0", requires: {}, signature: { blocked: false } },
    { index: 2, ok: true, id: "@fuyu/bad-official", version: "1.0.0", requires: {}, signature: { blocked: true } },
    { index: 3, ok: true, id: "@someone/needs-bad", version: "1.0.0", requires: { "@fuyu/bad-official": "^1.0.0" }, signature: { blocked: false } },
  ], installed);

  assert.equal(plan.order.indexOf("@fuyu/base") < plan.order.indexOf("@someone/app"), true);
  assert.deepEqual(plan.duplicates, []);
  assert.deepEqual(plan.cycles, []);
  const byDep = new Map(plan.missingDependencies.map((item) => [`${item.plugin}->${item.dependency}`, item]));
  assert.equal(byDep.get("@someone/app->@fuyu/missing")?.reason, "missing");
  assert.equal(byDep.get("@someone/app->@fuyu/installed-old")?.reason, "version-mismatch");
  assert.equal(byDep.get("@someone/app->@fuyu/installed-old")?.foundVersion, "0.9.0");
  assert.equal(byDep.get("@someone/needs-bad->@fuyu/bad-official")?.reason, "blocked-in-batch");
  assert.equal(byDep.has("@someone/app->@fuyu/base"), false);

  const dupAndCycle = planOfflinePackageBatch([
    { index: 0, ok: true, id: "@someone/a", version: "1.0.0", requires: { "@someone/b": "^1.0.0" }, signature: { blocked: false } },
    { index: 1, ok: true, id: "@someone/b", version: "1.0.0", requires: { "@someone/a": "^1.0.0" }, signature: { blocked: false } },
    { index: 2, ok: true, id: "@someone/a", version: "1.0.0", requires: {}, signature: { blocked: false } },
  ], new Map());
  assert.deepEqual(dupAndCycle.duplicates, [{ id: "@someone/a", indices: [0, 2] }]);
  assert.equal(dupAndCycle.cycles.length, 1);
});

test("offline inspectPackages and installFiles verify signatures, reject blocked official or missing-dependency batches atomically, and install dependency-ordered packages offline", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-offline-batch-"));
  const marketKey = generateSigningKey();
  try {
    const { pluginsDir, service } = createOfflineService(root, marketKey);
    const basePkg = makeSignedOfficialZip(marketKey, { name: "@fuyu/base-demo", version: "1.0.0" });
    const childPkg = makePluginZip({ name: "@someone/child", version: "1.0.0", requires: { "@fuyu/base-demo": "^1.0.0" } });
    const orphanPkg = makePluginZip({ name: "@someone/orphan", version: "1.0.0", requires: { "@fuyu/not-here": "^1.0.0" } });
    const unsignedOfficial = makePluginZip({ name: "@fuyu/fake-official", version: "1.0.0", official: true });

    const inspected = await service.inspectPackages({
      files: [
        { fileName: "child.fuyu", base64: childPkg.zip.toString("base64") },
        { fileName: "base.fuyu", base64: basePkg.zip.toString("base64") },
        { fileName: "fake.fuyu", base64: unsignedOfficial.zip.toString("base64") },
        { fileName: "broken.fuyu", base64: Buffer.from("not-a-zip").toString("base64") },
      ],
    });
    assert.equal(inspected.items.length, 4);
    assert.equal(inspected.items[0].ok, true);
    assert.deepEqual(inspected.items[0].satisfiedByBatch, ["@fuyu/base-demo"]);
    assert.deepEqual(inspected.items[0].missingDependencies, []);
    assert.equal(inspected.items[1].signature.status, "verified-market");
    assert.equal(inspected.items[2].signature.blocked, true);
    assert.equal(inspected.items[3].ok, false);
    assert.equal(inspected.canInstallAll, false);

    await assert.rejects(
      () => service.installFiles({ files: [{ fileName: "base.fuyu", base64: basePkg.zip.toString("base64") }] }),
      { code: "manual-disabled" },
    );

    await assert.rejects(
      () => service.installFiles({
        enableManual: true,
        files: [
          { fileName: "base.fuyu", base64: basePkg.zip.toString("base64") },
          { fileName: "fake.fuyu", base64: unsignedOfficial.zip.toString("base64") },
        ],
      }),
      { code: "bad-official-signature" },
    );
    assert.equal(existsSync(join(pluginsDir, "packages", "@fuyu", "base-demo")), false);

    await assert.rejects(
      () => service.installFiles({
        enableManual: true,
        files: [{ fileName: "orphan.fuyu", base64: orphanPkg.zip.toString("base64") }],
      }),
      (err) => err.code === "missing-dependency" && Array.isArray(err.data?.missingDependencies) && err.data.missingDependencies[0].dependency === "@fuyu/not-here",
    );
    assert.equal(existsSync(join(pluginsDir, "packages", "@someone", "orphan")), false);

    const installed = await service.installFiles({
      enableManual: true,
      files: [
        { fileName: "child.fuyu", base64: childPkg.zip.toString("base64"), expectedSha256: childPkg.sha256 },
        { fileName: "base.fuyu", base64: basePkg.zip.toString("base64"), expectedSha256: basePkg.sha256 },
      ],
    });
    assert.deepEqual(installed.installed.map((item) => item.id), ["@fuyu/base-demo", "@someone/child"]);
    assert.deepEqual(installed.failed, []);
    assert.deepEqual(installed.missingDependencies, []);
    const yml = readYmlEntries(join(pluginsDir, "plugins.yml"));
    assert.equal(yml.get("@fuyu/base-demo")?.official, true);
    assert.equal(yml.get("@fuyu/base-demo")?.verified, true);
    assert.equal(yml.get("@someone/child")?.source, "manual");

    const withMissing = await service.installFiles({
      allowMissingDependencies: true,
      files: [{ fileName: "orphan.fuyu", base64: orphanPkg.zip.toString("base64") }],
    });
    assert.equal(withMissing.installed.length, 1);
    assert.equal(withMissing.missingDependencies[0].dependency, "@fuyu/not-here");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("market/v1 allows onboarding and settings windows to call installFiles while blocking untrusted windows, plugins, and settings-only methods from onboarding", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-onboarding-offline-"));
  const builtinsDir = mkdtempSync(join(tmpdir(), "fuyu-onboarding-builtins-"));
  let host = null;
  try {
    writeFileSync(
      join(builtinsDir, "builtins.json"),
      JSON.stringify({
        format: 1,
        plugins: [{ id: "updater", kind: "essential", root: "updater", host: "host/index.mjs", background: [], provides: ["market/v1"] }],
      }),
    );
    mkdirSync(join(builtinsDir, "updater", "host"), { recursive: true });
    const entryUrl = new URL("../../../src/desktop/ui/features/updater/host/index.mjs", import.meta.url).href;
    writeFileSync(join(builtinsDir, "updater", "host", "index.mjs"), `export { name, apply } from ${JSON.stringify(entryUrl)};\n`);
    writeFileSync(join(root, "plugins.yml"), "[]\n");
    host = await startHost({ dir: root, builtins: builtinsDir, appVersion: "0.3.19" });
    await host.settle();

    const fromWindow = (window, method, params) => host.serviceHub.windowCall("service.call", { service: marketV1.name, method, params }, window);
    const fromPlugin = (plugin, method, params) => host.serviceHub.invoke(marketV1.name, method, params, { plugin });

    const pkg = makePluginZip({ name: "@localdev/offline-one", version: "1.0.0" });
    const payload = { files: [{ fileName: "one.fuyu", base64: pkg.zip.toString("base64") }], enableManual: true };

    for (const badWindow of ["island", "plugin-window", "", "Settings", "Onboarding", "main"]) {
      await assert.rejects(fromWindow(badWindow, "installFiles", payload), { code: "forbidden" }, badWindow);
    }
    await assert.rejects(fromPlugin("@evil/thief", "installFiles", payload), { code: "forbidden" });
    await assert.rejects(fromWindow("onboarding", "uninstall", { id: "@localdev/offline-one" }), { code: "forbidden" });
    await assert.rejects(fromWindow("onboarding", "addSource", { name: "x" }), { code: "forbidden" });

    const preview = await fromWindow("onboarding", "inspectPackages", { files: payload.files });
    assert.equal(preview.items[0].ok, true, preview.items[0].message);
    assert.equal(preview.items[0].id, "@localdev/offline-one");

    const installed = await fromWindow("onboarding", "installFiles", payload);
    assert.equal(installed.installed[0].id, "@localdev/offline-one");
    assert.ok(existsSync(join(root, "packages", "@localdev", "offline-one", "package.json")));
    await host.settle();
    const loaded = host.status().find((item) => item.id === "@localdev/offline-one");
    assert.equal(loaded?.state, "running");
  } finally {
    if (host) await host.stop();
    rmSync(root, { recursive: true, force: true });
    rmSync(builtinsDir, { recursive: true, force: true });
  }
});
