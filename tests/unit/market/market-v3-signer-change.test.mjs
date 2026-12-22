import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { generateSigningKey, packFiles, sha256Hex, signPackage } from "../../../packages/plugin-manifest/src/index.mjs";
import { signCommit, signText } from "../../../packages/plugin-market/src/index.mjs";
import { writeInstalledToYml } from "../../../packages/plugin-cli/src/installer.mjs";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { fileSignerChanged } from "../../../src/desktop/ui/features/updater/host/marketSignerChange.mjs";
import { readState, readYmlEntries, writeState } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";

const NOW = Date.parse("2026-12-21T12:00:00Z");
const ID = "@alice/tool";

function makeZip(version) {
  const pkg = {
    name: ID,
    version,
    type: "module",
    license: "MIT",
    repository: "https://github.com/alice/tool",
    engines: { fuyu: ">=0.3.10" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "工具", en: "Tool" },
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
  return packFiles([
    { path: "package.json", data: `${JSON.stringify(pkg, null, 2)}\n` },
    { path: "assets/icon.svg", data: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n" },
    { path: "dist/host.js", data: `export const name = 'tool-${version}';\nexport function apply() {}\n` },
  ]).zip;
}

function indexVersion(author) {
  const zip = makeZip("1.0.0");
  const repository = "https://github.com/alice/tool";
  const commit = "a".repeat(40);
  return {
    version: "1.0.0",
    repository,
    commit,
    engines: { fuyu: ">=0.3.10" },
    platforms: ["windows", "macos"],
    url: "https://market.example/tool-1.0.0.fuyu",
    sha256: sha256Hex(zip),
    size: zip.length,
    publishedAt: new Date(NOW - 7 * 86_400_000).toISOString(),
    reviewedAt: new Date(NOW - 7 * 86_400_000).toISOString(),
    authorSignature: signCommit({ name: ID, version: "1.0.0", repository, commit }, author.privateKey),
    manifest: { displayName: { "zh-CN": "工具", en: "Tool" }, description: { "zh-CN": "测试插件", en: "Test plugin" }, license: "MIT", nodeApis: [], network: [], provides: [], replaces: [], slots: ["island.page/v1"], inject: { required: [], optional: [] }, commands: [] },
    icon: { url: "https://market.example/icon.png", sha256: "b".repeat(64) },
  };
}

function writeIndexWithAuthor(dataDir, indexKey, author) {
  mkdirSync(dataDir, { recursive: true });
  const doc = {
    format: 3,
    serial: 1,
    generatedAt: new Date(NOW - 3600_000).toISOString(),
    expires: new Date(NOW + 6 * 86_400_000).toISOString(),
    plugins: [{ name: ID, publisher: { github: "alice", official: false }, authorKeys: [{ keyId: author.keyId, publicKey: author.publicKey }], versions: [indexVersion(author)] }],
  };
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  writeFileSync(join(dataDir, "index.v3.json"), text);
  writeFileSync(join(dataDir, "index.v3.json.sig"), `${JSON.stringify(signText(text, indexKey.privateKey), null, 2)}\n`);
}

async function harness(root, { failApproval = false, whileClearing = () => undefined } = {}) {
  const indexKey = generateSigningKey();
  const revocationKey = generateSigningKey();
  const author = generateSigningKey();
  const dataDir = join(root, "data", "updater");
  const pluginsDir = join(root, "plugins");
  writeIndexWithAuthor(dataDir, indexKey, author);
  const forgotten = [];
  const service = createMarketService({
    dataDir,
    pluginsDir,
    appVersion: "0.4.0",
    platform: "macos",
    trust: { index: [{ keyId: indexKey.keyId, publicKey: indexKey.publicKey }], revocation: [{ keyId: revocationKey.keyId, publicKey: revocationKey.publicKey }] },
    now: () => NOW,
    fetchImpl: async () => ({ ok: false, status: 404, text: async () => "offline", arrayBuffer: async () => new ArrayBuffer(0) }),
    forgetSecrets: (id) => forgotten.push(["secrets", id]),
    forgetApprovalGrant: async (id) => {
      if (failApproval) throw new Error("approvals store is locked");
      forgotten.push(["approval", id]);
    },
    forgetSystemGrant: (id) => {
      forgotten.push(["system", id]);
      whileClearing(dataDir);
    },
  });
  await service.setManualAllowed({ allowed: true });
  const authorSigned = (version) => signPackage(makeZip(version), "author", author.privateKey).toString("base64");
  const yml = () => readYmlEntries(join(pluginsDir, "plugins.yml")).get(ID);
  const trust = () => writeInstalledToYml(join(pluginsDir, "plugins.yml"), { id: ID, source: "manual", trusted: true });
  return { service, forgotten, authorSigned, yml, trust, state: () => readState(dataDir) };
}

async function withRoot(name, run) {
  const root = mkdtempSync(join(tmpdir(), `fuyu-signer-change-${name}-`));
  try {
    await run(root);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test("a file signed by nobody does not inherit the trust and grants of an author-signed plugin with the same id", async () => {
  await withRoot("unsigned", async (root) => {
    const { service, forgotten, authorSigned, yml, trust } = await harness(root);
    const first = await service.installFile({ base64: authorSigned("1.0.0") });
    trust();
    assert.equal(first.signature.status, "verified-author");
    assert.equal(yml()?.trusted, true);
    assert.deepEqual(forgotten, []);

    const unsigned = makeZip("1.1.0").toString("base64");
    const inspected = await service.inspectPackage({ base64: unsigned });
    assert.equal(inspected.signature.status, "missing");
    assert.equal(inspected.confirmation.signerChanged, true);
    assert.equal(inspected.confirmation.alreadyTrusted, undefined);

    const installed = await service.installFile({ base64: unsigned });
    assert.equal(installed.confirmation.signerChanged, true);
    assert.equal(yml()?.trusted, false);
    assert.deepEqual(forgotten, [["secrets", ID], ["approval", ID], ["system", ID]]);
  });
});

test("a batch import signed by nobody clears the earlier trust and grants too", async () => {
  await withRoot("batch", async (root) => {
    const { service, forgotten, authorSigned, yml, trust } = await harness(root);
    await service.installFile({ base64: authorSigned("1.0.0") });
    trust();
    const files = [{ fileName: "tool.fuyu", base64: makeZip("1.1.0").toString("base64") }];
    const inspected = await service.inspectPackages({ files });
    assert.equal(inspected.items[0].confirmation.signerChanged, true);
    assert.equal(inspected.items[0].confirmation.alreadyTrusted, undefined);
    await service.installFiles({ files });
    assert.equal(yml()?.trusted, false);
    assert.deepEqual(forgotten, [["secrets", ID], ["approval", ID], ["system", ID]]);
  });
});

for (const batch of [false, true]) test(`a ${batch ? "batch" : "file"} install keeps what was saved while the earlier grants were cleared, and records its signature`, async () => {
  await withRoot("meanwhile", async (root) => {
    const { service, authorSigned, state } = await harness(root, { whileClearing: (dataDir) => writeState(dataDir, { ...readState(dataDir), beta: { "@bob/other": true } }) });
    await service.installFile({ base64: authorSigned("1.0.0") });
    const base64 = makeZip("1.1.0").toString("base64");
    if (batch) await service.installFiles({ files: [{ fileName: "tool.fuyu", base64 }] });
    else await service.installFile({ base64 });
    assert.deepEqual([state().beta, state().manualSignatures[ID]?.version], [{ "@bob/other": true }, "1.1.0"]);
  });
});

test("an upgrade signed by the same author keeps the trust and grants", async () => {
  await withRoot("same", async (root) => {
    const { service, forgotten, authorSigned, yml, trust } = await harness(root);
    await service.installFile({ base64: authorSigned("1.0.0") });
    trust();
    const inspected = await service.inspectPackage({ base64: authorSigned("1.1.0") });
    assert.equal(inspected.signature.status, "verified-author");
    assert.equal(inspected.confirmation.signerChanged, undefined);
    assert.equal(inspected.confirmation.alreadyTrusted, true);
    await service.installFile({ base64: authorSigned("1.1.0") });
    assert.equal(yml()?.trusted, true);
    assert.deepEqual(forgotten, []);
  });
});

test("installing a differently signed file never carries trust over, even when the call asks for it", async () => {
  await withRoot("retrust", async (root) => {
    const { service, forgotten, authorSigned, yml, trust } = await harness(root);
    await service.installFile({ base64: authorSigned("1.0.0") });
    trust();
    await service.installFile({ base64: makeZip("1.1.0").toString("base64"), trusted: true });
    assert.equal(yml()?.trusted, false);
    assert.equal(forgotten.length, 3);
  });
});

test("an unsigned plugin the user trusted is not silently replaced by a different unsigned file", async () => {
  await withRoot("unsigned-before", async (root) => {
    const { service, forgotten, yml, trust } = await harness(root);
    const first = makeZip("1.0.0").toString("base64");
    await service.installFile({ base64: first });
    trust();
    assert.equal(yml()?.trusted, true);

    const again = await service.inspectPackage({ base64: first });
    assert.equal(again.confirmation.signerChanged, undefined);
    assert.equal(again.confirmation.alreadyTrusted, true);
    await service.installFile({ base64: first });
    assert.equal(yml()?.trusted, true);
    assert.deepEqual(forgotten, []);

    const other = makeZip("1.1.0").toString("base64");
    const inspected = await service.inspectPackage({ base64: other });
    assert.equal(inspected.confirmation.signerChanged, true);
    assert.equal(inspected.confirmation.alreadyTrusted, undefined);
    await service.installFile({ base64: other });
    assert.equal(yml()?.trusted, false);
    assert.deepEqual(forgotten, [["secrets", ID], ["approval", ID], ["system", ID]]);
  });
});

test("a replacement whose earlier permissions cannot be cleared is refused and the old copy stays", async () => {
  await withRoot("clear-fails", async (root) => {
    const { service, authorSigned, yml, trust } = await harness(root, { failApproval: true });
    await service.installFile({ base64: authorSigned("1.0.0") });
    trust();
    await assert.rejects(() => service.installFile({ base64: makeZip("1.1.0").toString("base64") }), { code: "grants-not-cleared" });
    assert.equal(yml()?.trusted, true);
    const files = [{ fileName: "tool.fuyu", base64: makeZip("1.2.0").toString("base64") }];
    await assert.rejects(() => service.installFiles({ files }), { code: "grants-not-cleared" });
    assert.equal((await service.catalog()).installed.find((item) => item.id === ID)?.version, "1.0.0");
  });
});

test("only the same trusted key, or the same bytes, keeps what the installed copy had", () => {
  const manual = { id: ID, version: "1.0.0", source: "manual" };
  const market = { id: ID, version: "1.0.0", source: "market" };
  const record = (status, keyId, sha256) => ({ [ID]: { version: "1.0.0", status, keyId, ...(sha256 ? { sha256 } : {}) } });
  const changed = (installed, manualSignatures, signature, extra = {}) => fileSignerChanged({ installed, manualSignatures, signature, id: ID, ...extra });
  const sha = "a".repeat(64);
  assert.equal(changed(undefined, {}, { status: "missing" }), false);
  assert.equal(changed(market, {}, { status: "missing" }), true);
  assert.equal(changed(market, {}, { status: "verified-market" }), false);
  assert.equal(changed(market, {}, { status: "verified-author", keyId: "k1" }), true);
  assert.equal(changed(market, {}, { status: "verified-author", keyId: "k1" }, { trustedAuthors: { [ID]: { keyId: "k1" } } }), false);
  assert.equal(changed(manual, record("verified-author", "k1"), { status: "verified-author", keyId: "k1" }), false);
  assert.equal(changed(manual, record("verified-author", "k1"), { status: "verified-author", keyId: "k2" }), true);
  assert.equal(changed(manual, record("verified-author", "k1"), { status: "verified-market", keyId: "m" }), true);
  assert.equal(changed(manual, record("unverified", null), { status: "missing" }), true);
  assert.equal(changed(manual, record("unverified", null), { status: "verified-author", keyId: "k1" }), true);
  assert.equal(changed(manual, record("unverified", null, sha), { status: "missing" }, { sha256: sha }), false);
  assert.equal(changed({ ...manual, version: "0.9.0" }, record("verified-author", "k1"), { status: "verified-author", keyId: "k1" }), true);
});
