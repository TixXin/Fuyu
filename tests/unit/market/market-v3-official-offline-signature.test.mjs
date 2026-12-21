import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { restrictedEntry } from "../../../packages/plugin-base/src/host/peer.mjs";
import { generateSigningKey, packFiles, sha256Hex, signPackage } from "../../../packages/plugin-manifest/src/index.mjs";
import { signText } from "../../../packages/plugin-market/src/index.mjs";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { readYmlEntries } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";

const NOW = Date.parse("2026-12-20T12:00:00Z");
const iso = (ms) => new Date(ms).toISOString();

function makeOfficialZip({
  name = "@fuyu/stock",
  version = "1.6.2",
  hostCode = "export const name = 'stock';\nexport function apply() {}\n",
} = {}) {
  const pkg = {
    name,
    version,
    type: "module",
    license: "MIT",
    repository: "https://github.com/TixXin/fuyu",
    engines: { fuyu: ">=0.3.10" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "官方测试插件", en: "Official test plugin" },
      categories: ["utilities"],
      icon: "assets/icon.svg",
      platforms: ["windows", "macos"],
      host: "dist/host.js",
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
      inject: { required: [], optional: [] },
      commands: [],
      builtWith: "2.0.0",
    },
  };
  const { zip } = packFiles([
    { path: "package.json", data: `${JSON.stringify(pkg, null, 2)}\n` },
    { path: "assets/icon.svg", data: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n" },
    { path: "dist/host.js", data: hostCode },
  ]);
  return { zip, sha256: sha256Hex(zip), pkg };
}

const DAY = 86_400_000;

function makeOfficialIndexDoc(entries, { serial = 1, now = NOW, revokedSerial } = {}) {
  return {
    format: 3,
    serial,
    ...(revokedSerial !== undefined ? { revokedSerial } : {}),
    generatedAt: iso(now - 3600_000),
    expires: iso(now + 6 * DAY),
    plugins: entries.map(({ name, version, zipInfo }) => ({
      name,
      publisher: { github: "TixXin", official: true },
      authorKeys: [],
      versions: [{
        version,
        repository: "https://github.com/TixXin/fuyu",
        commit: "c".repeat(40),
        engines: { fuyu: ">=0.3.10" },
        platforms: ["windows", "macos"],
        url: `https://market.example/${name.slice(1).replace("/", "-")}-${version}.fuyu`,
        sha256: zipInfo.sha256,
        size: zipInfo.zip.length,
        publishedAt: iso(now - 7 * DAY),
        reviewedAt: iso(now - 7 * DAY),
        manifest: {
          displayName: zipInfo.pkg.fuyu.displayName,
          description: zipInfo.pkg.fuyu.description,
          license: "MIT",
          nodeApis: [],
          network: [],
          provides: [],
          replaces: [],
          slots: [],
          inject: { required: [], optional: [] },
          commands: [],
        },
        icon: { url: "https://market.example/icon.png", sha256: "d".repeat(64) },
      }],
    })),
  };
}

function writeOfficialIndex(dataDir, indexKey, entries, options = {}) {
  mkdirSync(dataDir, { recursive: true });
  const doc = makeOfficialIndexDoc(entries, options);
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  writeFileSync(join(dataDir, "index.v3.json"), text);
  writeFileSync(join(dataDir, "index.v3.json.sig"), `${JSON.stringify(signText(text, indexKey.privateKey), null, 2)}\n`);
  return { doc, text };
}

function makeRevokedDoc(entries = [], { serial = 1, now = NOW, generatedAt = now - 3600_000, expires = now + 30 * DAY, withdrawn = [] } = {}) {
  return {
    format: 3,
    serial,
    generatedAt: iso(generatedAt),
    expires: iso(expires),
    entries,
    withdrawn,
  };
}

function writeRevokedCache(dataDir, revocationKey, entries = [], options = {}) {
  mkdirSync(dataDir, { recursive: true });
  const doc = makeRevokedDoc(entries, options);
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  writeFileSync(join(dataDir, "revoked.v3.json"), text);
  writeFileSync(join(dataDir, "revoked.v3.json.sig"), `${JSON.stringify(signText(text, revocationKey.privateKey), null, 2)}\n`);
  return { doc, text };
}

function createService(root, indexKey, revocationKey, nowOrFn = NOW, fetchImpl = null) {
  const dataDir = join(root, "data", "updater");
  const pluginsDir = join(root, "plugins");
  mkdirSync(dataDir, { recursive: true });
  mkdirSync(pluginsDir, { recursive: true });
  return {
    dataDir,
    pluginsDir,
    service: createMarketService({
      dataDir,
      pluginsDir,
      appVersion: "0.4.0",
      platform: "macos",
      trust: {
        index: [{ keyId: indexKey.keyId, publicKey: indexKey.publicKey }],
        revocation: [{ keyId: revocationKey.keyId, publicKey: revocationKey.publicKey }],
      },
      indexUrl: "https://market.example/index.v3.json",
      revokedUrl: "https://market.example/revoked.v3.json",
      now: typeof nowOrFn === "function" ? nowOrFn : () => nowOrFn,
      fetchImpl: fetchImpl ?? (async () => {
        throw new Error("offline");
      }),
    }),
  };
}

test("official @fuyu/* release package without embedded signature verifies via verified cached index SHA-256 and rejects tampered, forged, or expired caches", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-official-offline-sig-"));
  try {
    const indexKey = generateSigningKey();
    const wrongKey = generateSigningKey();
    const revocationKey = generateSigningKey();
    const { dataDir, pluginsDir, service } = createService(root, indexKey, revocationKey);
    await service.setManualAllowed({ allowed: true });

    const releasePkg = makeOfficialZip({ name: "@fuyu/stock", version: "1.6.2" });
    const beforeCache = await service.inspectPackage({ base64: releasePkg.zip.toString("base64") });
    assert.equal(beforeCache.signature.status, "missing");
    assert.equal(beforeCache.signature.blocked, true);
    assert.equal(beforeCache.signature.reason, "no-market-index");
    await assert.rejects(
      () => service.installFile({ base64: releasePkg.zip.toString("base64") }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "no-market-index",
    );

    writeOfficialIndex(dataDir, indexKey, [{ name: "@fuyu/stock", version: "1.6.2", zipInfo: releasePkg }]);
    writeRevokedCache(dataDir, revocationKey, [], { serial: 1 });

    const afterCache = await service.inspectPackage({ base64: releasePkg.zip.toString("base64") });
    assert.equal(afterCache.signature.status, "verified-market");
    assert.equal(afterCache.signature.role, "market");
    assert.equal(afterCache.signature.keyId, indexKey.keyId);
    assert.equal(afterCache.signature.officialScope, true);
    assert.equal(afterCache.signature.blocked, false);
    assert.equal(afterCache.confirmation.official, true);
    assert.equal(afterCache.confirmation.unreviewed, false);

    const alteredPkg = makeOfficialZip({
      name: "@fuyu/stock",
      version: "1.6.2",
      hostCode: "export const name = 'altered';\nexport function apply() {}\n",
    });
    const inspectedAltered = await service.inspectPackage({ base64: alteredPkg.zip.toString("base64") });
    assert.equal(inspectedAltered.signature.status, "missing");
    assert.equal(inspectedAltered.signature.blocked, true);
    assert.equal(inspectedAltered.signature.reason, "not-in-index");
    await assert.rejects(
      () => service.installFile({ base64: alteredPkg.zip.toString("base64") }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "not-in-index",
    );

    const wrongSigned = signPackage(releasePkg.zip, "market", wrongKey.privateKey);
    const inspectedWrong = await service.inspectPackage({ base64: wrongSigned.toString("base64") });
    assert.equal(inspectedWrong.signature.status, "mismatch");
    assert.equal(inspectedWrong.signature.blocked, true);
    assert.equal(inspectedWrong.signature.reason, "mismatch");

    const installed = await service.installFile({ base64: releasePkg.zip.toString("base64") });
    assert.equal(installed.signature.status, "verified-market");
    assert.equal(installed.confirmation.official, true);
    const ymlEntry = readYmlEntries(join(pluginsDir, "plugins.yml")).get("@fuyu/stock");
    assert.equal(ymlEntry?.official, true);
    assert.equal(ymlEntry?.verified, true);
    assert.equal(restrictedEntry(ymlEntry), false);

    const { service: expiredService } = createService(root, indexKey, revocationKey, NOW + 10 * 86_400_000);
    const inspectedExpired = await expiredService.inspectPackage({ base64: releasePkg.zip.toString("base64") });
    assert.equal(inspectedExpired.signature.blocked, true);
    assert.equal(inspectedExpired.signature.reason, "no-market-index");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("offline batch verifies unsigned official release packages when matching verified cached index exists", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-official-batch-cached-"));
  try {
    const indexKey = generateSigningKey();
    const revocationKey = generateSigningKey();
    const { dataDir, pluginsDir, service } = createService(root, indexKey, revocationKey);
    await service.setManualAllowed({ allowed: true });

    const officialPkg = makeOfficialZip({ name: "@fuyu/world-clock", version: "1.3.2" });
    writeOfficialIndex(dataDir, indexKey, [{ name: "@fuyu/world-clock", version: "1.3.2", zipInfo: officialPkg }]);
    writeRevokedCache(dataDir, revocationKey, [], { serial: 1 });

    const files = [{ fileName: "fuyu-world-clock-1.3.2.fuyu", base64: officialPkg.zip.toString("base64") }];
    const inspected = await service.inspectPackages({ files });
    assert.deepEqual(inspected.installableIds, ["@fuyu/world-clock"]);
    assert.equal(inspected.items[0].ok, true);
    assert.equal(inspected.items[0].willInstall, true);
    assert.equal(inspected.items[0].signature.status, "verified-market");

    const installed = await service.installFiles({ files, allowPartial: true });
    assert.deepEqual(installed.installed.map((item) => item.id), ["@fuyu/world-clock"]);
    assert.deepEqual(installed.failed, []);
    assert.equal(readYmlEntries(join(pluginsDir, "plugins.yml")).get("@fuyu/world-clock")?.official, true);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
