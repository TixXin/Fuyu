import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { generateSigningKey, packFiles, readPackage, sha256Hex, signPackage } from "../../../packages/plugin-manifest/src/index.mjs";
import { signCommit, signText } from "../../../packages/plugin-market/src/index.mjs";
import { writeInstalledToYml } from "../../../packages/plugin-cli/src/installer.mjs";
import { DEFAULT_TRUST, createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { readYmlEntries } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { restrictedEntry } from "../../../packages/plugin-base/src/host/peer.mjs";

const NOW = Date.parse("2026-11-18T12:00:00Z");
const iso = (ms) => new Date(ms).toISOString();

function makeFuyuZip({
  name = "@someone/clock",
  version = "1.0.0",
  repository = "https://github.com/someone/clock",
  official = false,
  hostCode = "export const name = 'clock';\nexport function apply() {}\n",
} = {}) {
  const pkg = {
    name,
    version,
    type: "module",
    license: "MIT",
    repository: official ? "https://github.com/TixXin/fuyu" : repository,
    engines: { fuyu: ">=0.3.10" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": official ? "官方小组件" : "时钟", en: official ? "Official Widget" : "Clock" },
      description: { "zh-CN": "测试插件", en: "Test plugin" },
      categories: ["utilities"],
      icon: "assets/icon.svg",
      platforms: ["windows", "macos"],
      host: "dist/host.js",
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: ["island.page/v1"],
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

function tamperSignedZip(signedZip) {
  const parsed = readPackage(signedZip);
  const files = parsed.files.map((item) => (
    item.path === "dist/host.js"
      ? { path: item.path, data: Buffer.from("export const name = 'tampered';\nexport function apply() {}\n") }
      : item
  ));
  const sig = Buffer.from(`${JSON.stringify(parsed.signatures, null, 2)}\n`, "utf8");
  return packFiles([...files, { path: "fuyu-signature.json", data: sig }], { normalizeText: false }).zip;
}

function writeCachedIndex(dataDir, indexKey, plugins, serial = 1) {
  mkdirSync(dataDir, { recursive: true });
  const doc = {
    format: 3,
    serial,
    generatedAt: iso(NOW - 3600_000),
    expires: iso(NOW + 6 * 86_400_000),
    plugins,
  };
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  const sig = signText(text, indexKey.privateKey);
  writeFileSync(join(dataDir, "index.v3.json"), text);
  writeFileSync(join(dataDir, "index.v3.json.sig"), `${JSON.stringify(sig, null, 2)}\n`);
}

function makeIndexPlugin({ name, version, repository, author, zipInfo }) {
  const commit = "a".repeat(40);
  const fuyu = zipInfo.pkg.fuyu;
  return {
    name,
    publisher: { github: "someone", official: false },
    authorKeys: [{ keyId: author.keyId, publicKey: author.publicKey }],
    versions: [{
      version,
      repository,
      commit,
      engines: { fuyu: ">=0.3.10" },
      platforms: ["windows", "macos"],
      url: "https://market.example/clock-1.0.0.fuyu",
      sha256: zipInfo.sha256,
      size: zipInfo.zip.length,
      publishedAt: iso(NOW - 7 * 86_400_000),
      reviewedAt: iso(NOW - 7 * 86_400_000),
      authorSignature: signCommit({ name, version, repository, commit }, author.privateKey),
      manifest: {
        displayName: fuyu.displayName,
        description: fuyu.description,
        license: "MIT",
        nodeApis: fuyu.nodeApis,
        network: fuyu.network,
        provides: fuyu.provides,
        replaces: fuyu.replaces,
        slots: fuyu.slots,
        inject: fuyu.inject,
        commands: [],
      },
      icon: { url: "https://market.example/icon.png", sha256: "b".repeat(64) },
    }],
  };
}

function createHarness(root, indexKey, revocationKey) {
  const dataDir = join(root, "data", "updater");
  const pluginsDir = join(root, "plugins");
  const trust = {
    index: [{ keyId: indexKey.keyId, publicKey: indexKey.publicKey }],
    revocation: [{ keyId: revocationKey.keyId, publicKey: revocationKey.publicKey }],
  };
  const service = createMarketService({
    dataDir,
    pluginsDir,
    appVersion: "0.4.0",
    platform: "macos",
    trust,
    now: () => NOW,
    fetchImpl: async () => ({ ok: false, status: 404, text: async () => "offline", arrayBuffer: async () => new ArrayBuffer(0) }),
  });
  return { dataDir, pluginsDir, service };
}

test("official @fuyu/* manual packages require pinned market signature and reject missing, wrong-key, or tampered packages", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-manual-sig-official-"));
  try {
    const indexKey = generateSigningKey();
    const wrongKey = generateSigningKey();
    const revocationKey = generateSigningKey();
    const { service } = createHarness(root, indexKey, revocationKey);
    await service.setManualAllowed({ allowed: true });

    const raw = makeFuyuZip({ name: "@fuyu/notes", version: "1.0.0", official: true });
    const inspectedMissing = await service.inspectPackage({ base64: raw.zip.toString("base64") });
    assert.equal(inspectedMissing.signature.status, "missing");
    assert.equal(inspectedMissing.signature.officialScope, true);
    assert.equal(inspectedMissing.signature.blocked, true);
    assert.equal(inspectedMissing.signature.reason, "no-market-index");
    assert.equal(inspectedMissing.confirmation.official, false);
    await assert.rejects(
      () => service.installFile({ base64: raw.zip.toString("base64") }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "no-market-index",
    );

    const wrongSigned = signPackage(raw.zip, "market", wrongKey.privateKey);
    const inspectedWrong = await service.inspectPackage({ base64: wrongSigned.toString("base64") });
    assert.equal(inspectedWrong.signature.status, "mismatch");
    assert.equal(inspectedWrong.signature.officialScope, true);
    assert.equal(inspectedWrong.signature.blocked, true);
    assert.equal(inspectedWrong.signature.reason, "mismatch");
    await assert.rejects(
      () => service.installFile({ base64: wrongSigned.toString("base64") }),
      (err) => err?.code === "bad-official-signature" && err?.data?.reason === "mismatch",
    );

    const validSigned = signPackage(raw.zip, "market", indexKey.privateKey);
    const tampered = tamperSignedZip(validSigned);
    const inspectedTampered = await service.inspectPackage({ base64: tampered.toString("base64") });
    assert.equal(inspectedTampered.signature.status, "mismatch");
    assert.equal(inspectedTampered.signature.blocked, true);
    await assert.rejects(
      () => service.installFile({ base64: tampered.toString("base64") }),
      (err) => err?.code === "bad-official-signature",
    );

    const inspectedValid = await service.inspectPackage({ base64: validSigned.toString("base64") });
    assert.equal(inspectedValid.signature.status, "verified-market");
    assert.equal(inspectedValid.signature.role, "market");
    assert.equal(inspectedValid.signature.keyId, indexKey.keyId);
    assert.equal(inspectedValid.signature.officialScope, true);
    assert.equal(inspectedValid.signature.blocked, false);
    assert.equal(inspectedValid.confirmation.official, true);
    assert.equal(inspectedValid.confirmation.unreviewed, false);

    const installed = await service.installFile({ base64: validSigned.toString("base64") });
    assert.equal(installed.signature.status, "verified-market");
    assert.equal(installed.confirmation.official, true);
    const ymlEntry = readYmlEntries(join(root, "plugins", "plugins.yml")).get("@fuyu/notes");
    assert.equal(ymlEntry?.source, "manual");
    assert.equal(ymlEntry?.verified, true);
    assert.equal(ymlEntry?.official, true);
    assert.equal(restrictedEntry(ymlEntry), false);
    const snap = await service.catalog();
    const row = snap.installed.find((item) => item.id === "@fuyu/notes");
    assert.equal(row?.source, "manual");
    assert.deepEqual(row?.signature, {
      status: "verified-market",
      role: "market",
      keyId: indexKey.keyId,
      reason: null,
    });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("DEFAULT_TRUST pins the official key and blocks forged @fuyu/* packages by default", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-manual-sig-default-"));
  try {
    const rogueKey = generateSigningKey();
    assert.equal(DEFAULT_TRUST.index[0].keyId, "d5a27e09caa2594b");
    const service = createMarketService({
      dataDir: join(root, "data", "updater"),
      pluginsDir: join(root, "plugins"),
      appVersion: "0.4.0",
      platform: "macos",
      now: () => NOW,
    });
    await service.setManualAllowed({ allowed: true });
    const raw = makeFuyuZip({ name: "@fuyu/fake", version: "1.0.0", official: true });
    const forged = signPackage(raw.zip, "market", rogueKey.privateKey);
    const inspected = await service.inspectPackage({ base64: forged.toString("base64") });
    assert.equal(inspected.signature.status, "mismatch");
    assert.equal(inspected.signature.blocked, true);
    await assert.rejects(
      () => service.installFile({ base64: forged.toString("base64") }),
      (err) => err?.code === "bad-official-signature",
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("third-party manual packages distinguish verified-market, verified-author with key pinning, missing, and mismatch", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-manual-sig-thirdparty-"));
  try {
    const indexKey = generateSigningKey();
    const revocationKey = generateSigningKey();
    const authorKey = generateSigningKey();
    const otherAuthorKey = generateSigningKey();
    const { dataDir, service } = createHarness(root, indexKey, revocationKey);
    await service.setManualAllowed({ allowed: true });

    const base = makeFuyuZip({ name: "@someone/clock", version: "1.0.0" });
    writeCachedIndex(dataDir, indexKey, [
      makeIndexPlugin({ name: "@someone/clock", version: "1.0.0", repository: "https://github.com/someone/clock", author: authorKey, zipInfo: base }),
    ]);

    const marketSigned = signPackage(base.zip, "market", indexKey.privateKey);
    const inspectedMarket = await service.inspectPackage({ base64: marketSigned.toString("base64") });
    assert.equal(inspectedMarket.signature.status, "verified-market");
    assert.equal(inspectedMarket.signature.blocked, false);
    assert.equal(inspectedMarket.confirmation.unreviewed, false);

    const authorSigned = signPackage(base.zip, "author", authorKey.privateKey);
    const inspectedAuthor = await service.inspectPackage({ base64: authorSigned.toString("base64") });
    assert.equal(inspectedAuthor.signature.status, "verified-author");
    assert.equal(inspectedAuthor.signature.keyId, authorKey.keyId);
    assert.equal(inspectedAuthor.signature.blocked, false);
    await service.installFile({ base64: authorSigned.toString("base64") });
    const afterAuthor = await service.catalog();
    assert.deepEqual(afterAuthor.installed.find((item) => item.id === "@someone/clock")?.signature, {
      status: "verified-author",
      role: "author",
      keyId: authorKey.keyId,
      reason: null,
    });
    const stateAfterPin = JSON.parse(readFileSync(join(dataDir, "market-state.json"), "utf8"));
    assert.equal(stateAfterPin.trustedAuthors["@someone/clock"].keyId, authorKey.keyId);
    assert.equal(stateAfterPin.trustedAuthors["@someone/clock"].publicKey, authorKey.publicKey);

    const v2 = makeFuyuZip({ name: "@someone/clock", version: "1.1.0" });
    writeCachedIndex(dataDir, indexKey, [
      makeIndexPlugin({ name: "@someone/clock", version: "1.1.0", repository: "https://github.com/someone/clock", author: otherAuthorKey, zipInfo: v2 }),
    ], 2);
    const unendorsedOther = signPackage(v2.zip, "author", otherAuthorKey.privateKey);
    const inspectedPinnedMismatch = await service.inspectPackage({ base64: unendorsedOther.toString("base64") });
    assert.equal(inspectedPinnedMismatch.signature.status, "mismatch");
    assert.equal(inspectedPinnedMismatch.signature.blocked, false);

    const unsignedZip = makeFuyuZip({ name: "@other/tool", version: "1.0.0", repository: "https://github.com/other/tool" });
    const inspectedUnsigned = await service.inspectPackage({ base64: unsignedZip.zip.toString("base64") });
    assert.equal(inspectedUnsigned.signature.status, "missing");
    assert.equal(inspectedUnsigned.signature.blocked, false);
    await service.installFile({ base64: unsignedZip.zip.toString("base64") });
    const ymlUnsigned = readYmlEntries(join(root, "plugins", "plugins.yml")).get("@other/tool");
    assert.equal(ymlUnsigned?.verified, false);
    assert.equal(ymlUnsigned?.trusted, false);
    assert.equal(restrictedEntry(ymlUnsigned), true);
    assert.equal((await service.inspectPackage({ base64: unsignedZip.zip.toString("base64") })).confirmation.alreadyTrusted, undefined);

    await service.installFile({ base64: unsignedZip.zip.toString("base64"), trusted: true });
    assert.equal(readYmlEntries(join(root, "plugins", "plugins.yml")).get("@other/tool")?.trusted, false, "only the native trust question grants trust");
    writeInstalledToYml(join(root, "plugins", "plugins.yml"), { id: "@other/tool", source: "manual", trusted: true });
    const ymlTrusted = readYmlEntries(join(root, "plugins", "plugins.yml")).get("@other/tool");
    assert.equal(ymlTrusted?.trusted, true);
    assert.equal(restrictedEntry(ymlTrusted), false);
    assert.equal((await service.inspectPackage({ base64: unsignedZip.zip.toString("base64") })).confirmation.alreadyTrusted, true);

    const afterUnsigned = await service.catalog();
    assert.deepEqual(afterUnsigned.installed.find((item) => item.id === "@other/tool")?.signature, {
      status: "unverified",
      role: null,
      keyId: null,
      reason: "missing",
    });

    const tamperedThirdParty = tamperSignedZip(signPackage(unsignedZip.zip, "author", otherAuthorKey.privateKey));
    const inspectedTampered = await service.inspectPackage({ base64: tamperedThirdParty.toString("base64") });
    assert.equal(inspectedTampered.signature.status, "mismatch");
    assert.equal(inspectedTampered.signature.blocked, false);
    await service.installFile({ base64: tamperedThirdParty.toString("base64") });
    const afterTampered = await service.catalog();
    assert.deepEqual(afterTampered.installed.find((item) => item.id === "@other/tool")?.signature, {
      status: "unverified",
      role: null,
      keyId: null,
      reason: "mismatch",
    });

    await service.uninstall({ id: "@other/tool" });
    const stateAfterUninstall = JSON.parse(readFileSync(join(dataDir, "market-state.json"), "utf8"));
    assert.equal(stateAfterUninstall.manualSignatures["@other/tool"], undefined);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
