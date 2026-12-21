import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { generateSigningKey, packFiles, sha256Hex } from "../../../packages/plugin-manifest/src/index.mjs";
import { signText } from "../../../packages/plugin-market/src/index.mjs";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";

const DAY = 86_400_000;
const BASE_NOW = Date.parse("2026-12-20T12:00:00Z");
const iso = (ms) => new Date(ms).toISOString();
const INDEX_URL = "https://market.example/index.v3.json";
const REVOKED_URL = "https://market.example/revoked.v3.json";

function makeZip({ name, version = "1.0.0", official = false, requires = {}, hostCode } = {}) {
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
      description: { "zh-CN": "测试插件", en: "Test plugin" },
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
    { path: "dist/host.js", data: hostCode ?? `export const name = ${JSON.stringify(name)};\nexport function apply() {}\n` },
  ]);
  return { zip, sha256: sha256Hex(zip), pkg };
}

function signDoc(doc, privateKey) {
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  const sigText = `${JSON.stringify(signText(text, privateKey), null, 2)}\n`;
  return { text, sigText };
}

function makeIndexDoc(entries, { serial = 1, now = BASE_NOW, revokedSerial, expires = now + 6 * DAY } = {}) {
  return {
    format: 3,
    serial,
    ...(revokedSerial !== undefined ? { revokedSerial } : {}),
    generatedAt: iso(now - 3600_000),
    expires: iso(expires),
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

function makeRevokedDoc(entries = [], { serial = 1, now = BASE_NOW, generatedAt = now - 3600_000, expires = now + 30 * DAY, withdrawn = [] } = {}) {
  return {
    format: 3,
    serial,
    generatedAt: iso(generatedAt),
    expires: iso(expires),
    entries,
    withdrawn,
  };
}

const textRes = (body, status = 200) => ({ ok: status >= 200 && status < 300, status, text: async () => body });

function createHarness(prefix) {
  const root = mkdtempSync(join(tmpdir(), prefix));
  const dataDir = join(root, "data", "updater");
  const pluginsDir = join(root, "plugins");
  mkdirSync(dataDir, { recursive: true });
  mkdirSync(pluginsDir, { recursive: true });
  const indexKey = generateSigningKey();
  const revocationKey = generateSigningKey();
  const clock = { now: BASE_NOW };
  const routes = new Map();
  const service = createMarketService({
    dataDir,
    pluginsDir,
    appVersion: "0.4.0",
    platform: "macos",
    trust: {
      index: [{ keyId: indexKey.keyId, publicKey: indexKey.publicKey }],
      revocation: [{ keyId: revocationKey.keyId, publicKey: revocationKey.publicKey }],
    },
    indexUrl: INDEX_URL,
    revokedUrl: REVOKED_URL,
    now: () => clock.now,
    fetchImpl: async (url) => {
      const handler = routes.get(String(url));
      if (!handler) throw new Error("offline");
      return handler();
    },
  });
  const writeIndex = (doc, key = indexKey) => {
    const signed = signDoc(doc, key.privateKey);
    writeFileSync(join(dataDir, "index.v3.json"), signed.text);
    writeFileSync(join(dataDir, "index.v3.json.sig"), signed.sigText);
  };
  const writeRevoked = (doc, key = revocationKey) => {
    const signed = signDoc(doc, key.privateKey);
    writeFileSync(join(dataDir, "revoked.v3.json"), signed.text);
    writeFileSync(join(dataDir, "revoked.v3.json.sig"), signed.sigText);
  };
  const serveIndex = (doc, key = indexKey) => {
    const signed = signDoc(doc, key.privateKey);
    routes.set(INDEX_URL, () => textRes(signed.text));
    routes.set(`${INDEX_URL}.sig`, () => textRes(signed.sigText));
  };
  const serveRevoked = (doc, key = revocationKey) => {
    const signed = signDoc(doc, key.privateKey);
    routes.set(REVOKED_URL, () => textRes(signed.text));
    routes.set(`${REVOKED_URL}.sig`, () => textRes(signed.sigText));
  };
  return {
    root,
    dataDir,
    pluginsDir,
    indexKey,
    revocationKey,
    clock,
    routes,
    service,
    writeIndex,
    writeRevoked,
    serveIndex,
    serveRevoked,
    cleanup: () => rmSync(root, { recursive: true, force: true }),
  };
}

test("cached index rejects rollback below lastIndexSerial, wrong signing key, tampered signature, and version mismatch", async () => {
  const h = createHarness("fuyu-index-rollback-");
  try {
    await h.service.setManualAllowed({ allowed: true });
    const oldPkg = makeZip({ name: "@fuyu/stock", version: "1.5.0", official: true });
    const newPkg = makeZip({ name: "@fuyu/stock", version: "1.6.2", official: true });
    const wrongVerPkg = makeZip({ name: "@fuyu/stock", version: "1.6.3", official: true });

    h.serveIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: newPkg }], { serial: 5, revokedSerial: 2 }));
    h.serveRevoked(makeRevokedDoc([], { serial: 2 }));
    await h.service.refresh();
    h.routes.clear();

    const verifiedNew = await h.service.inspectPackage({ base64: newPkg.zip.toString("base64") });
    assert.equal(verifiedNew.signature.status, "verified-market");
    assert.equal(verifiedNew.signature.blocked, false);

    const inspectedWrongVer = await h.service.inspectPackage({ base64: wrongVerPkg.zip.toString("base64") });
    assert.equal(inspectedWrongVer.signature.blocked, true);
    assert.equal(inspectedWrongVer.signature.reason, "not-in-index");

    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.5.0", zipInfo: oldPkg }], { serial: 4, revokedSerial: 2 }));
    const rolledBack = await h.service.inspectPackage({ base64: oldPkg.zip.toString("base64") });
    assert.equal(rolledBack.signature.blocked, true);
    assert.equal(rolledBack.signature.reason, "no-market-index");
    await assert.rejects(
      () => h.service.installFile({ base64: oldPkg.zip.toString("base64") }),
      (err) => err?.code === "bad-official-signature",
    );
    const batchRolledBack = await h.service.inspectPackages({
      files: [{ fileName: "old.fuyu", base64: oldPkg.zip.toString("base64") }],
    });
    assert.deepEqual(batchRolledBack.installableIds, []);
    assert.equal(batchRolledBack.items[0].willInstall, false);
    assert.equal((await h.service.catalog()).plugins.length, 0);

    const rogueKey = generateSigningKey();
    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: newPkg }], { serial: 6, revokedSerial: 2 }), rogueKey);
    const wrongIndexKey = await h.service.inspectPackage({ base64: newPkg.zip.toString("base64") });
    assert.equal(wrongIndexKey.signature.blocked, true);

    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: newPkg }], { serial: 6, revokedSerial: 2 }));
    writeFileSync(join(h.dataDir, "index.v3.json.sig"), JSON.stringify({ keyId: h.indexKey.keyId, signature: "AAAA" }));
    const badIndexSig = await h.service.inspectPackage({ base64: newPkg.zip.toString("base64") });
    assert.equal(badIndexSig.signature.blocked, true);
  } finally {
    h.cleanup();
  }
});

test("official offline install fails closed when revocation cache is missing, expired, behind index, warned, or rolled back", async () => {
  const h = createHarness("fuyu-revocation-failclosed-");
  try {
    await h.service.setManualAllowed({ allowed: true });
    const stockPkg = makeZip({ name: "@fuyu/stock", version: "1.6.2", official: true });
    const b64 = stockPkg.zip.toString("base64");

    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: stockPkg }], { serial: 1, revokedSerial: 1 }));
    const missingRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(missingRev.signature.blocked, true);
    assert.equal(missingRev.signature.reason, "revocations-missing");
    await assert.rejects(
      () => h.service.installFile({ base64: b64 }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "revocations-missing",
    );
    const batchMissingRev = await h.service.inspectPackages({ files: [{ fileName: "stock.fuyu", base64: b64 }] });
    assert.equal(batchMissingRev.items[0].willInstall, false);
    assert.equal(batchMissingRev.items[0].skipReason?.code, "bad-official-signature");
    assert.equal(batchMissingRev.items[0].skipReason?.reason, "revocations-missing");

    h.serveIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: stockPkg }], { serial: 2, revokedSerial: 2, now: h.clock.now, expires: h.clock.now + 6 * DAY }));
    h.serveRevoked(makeRevokedDoc([], { serial: 2, now: h.clock.now, expires: h.clock.now + DAY }));
    await h.service.refresh();
    h.routes.clear();

    const freshOk = await h.service.inspectPackage({ base64: b64 });
    assert.equal(freshOk.signature.status, "verified-market");
    assert.equal(freshOk.signature.blocked, false);

    h.clock.now = BASE_NOW + 2 * DAY;
    const expiredRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(expiredRev.signature.blocked, true);
    assert.equal(expiredRev.signature.reason, "revocations-stale");
    await assert.rejects(
      () => h.service.installFile({ base64: b64 }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "revocations-stale",
    );
    const batchExpiredRev = await h.service.installFiles({ files: [{ fileName: "stock.fuyu", base64: b64 }], allowPartial: true });
    assert.deepEqual(batchExpiredRev.installed, []);
    assert.equal(batchExpiredRev.failed[0]?.code, "bad-official-signature");
    assert.equal(batchExpiredRev.failed[0]?.reason, "revocations-stale");

    h.clock.now = BASE_NOW;
    h.writeRevoked(makeRevokedDoc([], { serial: 2, now: h.clock.now, generatedAt: h.clock.now - 91 * DAY, expires: h.clock.now + 30 * DAY }));
    const lifetimeExpired = await h.service.inspectPackage({ base64: b64 });
    assert.equal(lifetimeExpired.signature.blocked, true);
    assert.equal(lifetimeExpired.signature.reason, "revocations-stale");

    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: stockPkg }], { serial: 3, revokedSerial: 5, now: h.clock.now }));
    h.writeRevoked(makeRevokedDoc([], { serial: 2, now: h.clock.now }));
    const behindRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(behindRev.signature.blocked, true);
    assert.equal(behindRev.signature.reason, "revocations-stale");

    const statePath = join(h.dataDir, "market-state.json");
    const forgedState = JSON.parse(readFileSync(statePath, "utf8"));
    forgedState.revocations.serial = 99;
    writeFileSync(statePath, `${JSON.stringify(forgedState, null, 2)}\n`);
    const forgedBehindRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(forgedBehindRev.signature.blocked, true);
    assert.equal(forgedBehindRev.signature.reason, "revocations-missing");

    forgedState.revocations.serial = 2;
    writeFileSync(statePath, `${JSON.stringify(forgedState, null, 2)}\n`);
    h.writeIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: stockPkg }], { serial: 3, revokedSerial: 2, now: h.clock.now }));
    h.writeRevoked(makeRevokedDoc([], { serial: 1, now: h.clock.now }));
    const rolledBackRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(rolledBackRev.signature.blocked, true);
    assert.equal(rolledBackRev.signature.reason, "revocations-missing");

    h.writeRevoked(makeRevokedDoc([], { serial: 2, now: h.clock.now }));
    h.serveIndex(makeIndexDoc([{ name: "@fuyu/stock", version: "1.6.2", zipInfo: stockPkg }], { serial: 4, now: h.clock.now }));
    h.routes.set(REVOKED_URL, () => textRes("", 503));
    const snapWarn = await h.service.refresh();
    assert.equal(snapWarn.revocationWarning, "network");
    h.routes.clear();
    const warnedRev = await h.service.inspectPackage({ base64: b64 });
    assert.equal(warnedRev.signature.blocked, true);
    assert.equal(warnedRev.signature.reason, "revocations-stale");
  } finally {
    h.cleanup();
  }
});

test("inspectPackage and inspectPackages share revocation checks with installFile and installFiles", async () => {
  const h = createHarness("fuyu-preview-revocations-");
  try {
    await h.service.setManualAllowed({ allowed: true });
    const healthyOfficial = makeZip({ name: "@fuyu/healthy", version: "1.0.0", official: true });
    const revokedOfficial = makeZip({ name: "@fuyu/bad-official", version: "1.0.0", official: true });
    const revokedThirdParty = makeZip({ name: "@someone/revoked-dep", version: "1.0.0" });
    const dependentThirdParty = makeZip({ name: "@someone/needs-revoked", version: "1.0.0", requires: { "@someone/revoked-dep": "^1.0.0" } });
    const warnedThirdParty = makeZip({ name: "@someone/warned", version: "1.0.0" });

    h.serveIndex(makeIndexDoc([
      { name: "@fuyu/healthy", version: "1.0.0", zipInfo: healthyOfficial },
      { name: "@fuyu/bad-official", version: "1.0.0", zipInfo: revokedOfficial },
    ], { serial: 2, revokedSerial: 2, now: h.clock.now, expires: h.clock.now + 6 * DAY }));
    h.serveRevoked(makeRevokedDoc([
      { id: "rev-off", name: "@fuyu/bad-official", version: "1.0.0", level: "disable", reason: { "zh-CN": "严重缺陷", en: "Critical flaw" } },
      { id: "rev-dep", name: "@someone/revoked-dep", version: "1.0.0", level: "disable", reason: { "zh-CN": "安全问题", en: "Security issue" } },
      { id: "rev-warn", name: "@someone/warned", version: "1.0.0", level: "warn", reason: { "zh-CN": "高耗电", en: "High battery use" } },
    ], { serial: 2, now: h.clock.now, expires: h.clock.now + DAY }));
    await h.service.refresh();
    h.routes.clear();

    const singleRevoked = await h.service.inspectPackage({ base64: revokedOfficial.zip.toString("base64") });
    assert.equal(singleRevoked.revocation?.level, "disable");
    assert.deepEqual(singleRevoked.revocation?.reasons, [{ "zh-CN": "严重缺陷", en: "Critical flaw" }]);
    await assert.rejects(
      () => h.service.installFile({ base64: revokedOfficial.zip.toString("base64") }),
      (err) => err?.code === "revoked",
    );

    const files = [
      { fileName: "healthy.fuyu", base64: healthyOfficial.zip.toString("base64") },
      { fileName: "bad-official.fuyu", base64: revokedOfficial.zip.toString("base64") },
      { fileName: "revoked-dep.fuyu", base64: revokedThirdParty.zip.toString("base64") },
      { fileName: "needs-revoked.fuyu", base64: dependentThirdParty.zip.toString("base64") },
      { fileName: "warned.fuyu", base64: warnedThirdParty.zip.toString("base64") },
    ];
    const preview = await h.service.inspectPackages({ files });
    assert.equal(preview.canInstallAll, false);
    assert.deepEqual(preview.installableIds, ["@fuyu/healthy", "@someone/warned"]);

    const byName = new Map(preview.items.map((item) => [item.fileName, item]));
    assert.equal(byName.get("healthy.fuyu")?.willInstall, true);
    assert.equal(byName.get("healthy.fuyu")?.revocation, null);
    assert.equal(byName.get("bad-official.fuyu")?.willInstall, false);
    assert.equal(byName.get("bad-official.fuyu")?.revocation?.level, "disable");
    assert.equal(byName.get("bad-official.fuyu")?.skipReason?.code, "revoked");
    assert.deepEqual(byName.get("bad-official.fuyu")?.skipReason?.reasons, [{ "zh-CN": "严重缺陷", en: "Critical flaw" }]);
    assert.equal(byName.get("revoked-dep.fuyu")?.willInstall, false);
    assert.equal(byName.get("revoked-dep.fuyu")?.skipReason?.code, "revoked");
    assert.equal(byName.get("needs-revoked.fuyu")?.willInstall, false);
    assert.equal(byName.get("needs-revoked.fuyu")?.skipReason?.code, "missing-dependency");
    assert.equal(byName.get("needs-revoked.fuyu")?.missingDependencies?.[0]?.reason, "blocked-in-batch");
    assert.equal(byName.get("warned.fuyu")?.willInstall, true);
    assert.equal(byName.get("warned.fuyu")?.revocation?.level, "warn");

    await assert.rejects(() => h.service.installFiles({ files }), (err) => err?.code === "revoked");
    assert.equal(existsSync(join(h.pluginsDir, "packages", "@fuyu", "healthy")), false);

    const partial = await h.service.installFiles({ files, allowPartial: true });
    assert.deepEqual(partial.installed.map((item) => item.id), ["@fuyu/healthy", "@someone/warned"]);
    assert.equal(partial.installed.length, preview.installableIds.length);
    assert.equal(partial.failed.find((item) => item.id === "@fuyu/bad-official")?.code, "revoked");
    assert.equal(partial.failed.find((item) => item.id === "@someone/revoked-dep")?.code, "revoked");
    assert.equal(partial.failed.find((item) => item.id === "@someone/needs-revoked")?.code, "missing-dependency");

    h.clock.now = BASE_NOW + 2 * DAY;
    const previewWhenExpired = await h.service.inspectPackages({
      files: [{ fileName: "bad-official.fuyu", base64: revokedOfficial.zip.toString("base64") }],
    });
    assert.equal(previewWhenExpired.items[0].willInstall, false);
    assert.equal(previewWhenExpired.items[0].skipReason?.code, "revoked");
  } finally {
    h.cleanup();
  }
});
