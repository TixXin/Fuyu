import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { packageDigest, sha256Hex } from "../../../packages/plugin-manifest/src/package.mjs";
import { verifyDigestSignature } from "../../../packages/plugin-manifest/src/signature.mjs";
import { readZip } from "../../../packages/plugin-manifest/src/zip.mjs";
import { publicKeyOf, verifyText } from "../../../packages/plugin-market/src/keys.mjs";
import { build, revoke, serve, testKeys } from "../../../scripts/next/market.mjs";

const pem = () => generateKeyPairSync("ed25519").privateKey.export({ format: "pem", type: "pkcs8" });
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2027, 0, 1);

function bench(t) {
  const base = mkdtempSync(join(tmpdir(), "market-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const [from, out] = [join(base, "plugins"), join(base, "site")];
  const plugin = (version, code = "code") => {
    mkdirSync(join(from, "tea", "assets"), { recursive: true });
    const about = '[title]\nzh = "泡茶"\nen = "Tea"\n[summary]\nzh = "泡茶"\nen = "Tea"\n[[points]]\nkind = "island.page/v2"\nid = "main"\n';
    writeFileSync(join(from, "tea", "plugin.toml"), `id = "@fuyu/tea"\nversion = "${version}"\nlicense = "MIT"\nicon = "assets/icon.svg"\nuses = ["timer/v1"]\n${about}`);
    writeFileSync(join(from, "tea", "assets", "icon.svg"), "<svg/>\n");
    writeFileSync(join(from, "tea", "plugin.wasm"), code);
  };
  const keys = { indexKey: pem(), revocationKey: pem() };
  const said = [];
  const run = (now, more = {}) => build({ from, out, packagesUrl: "https://example.com/packages/", commit: "0".repeat(40), now, say: (line) => said.push(line), ...keys, ...more });
  const read = (name) => readFileSync(join(out, name), "utf8");
  return { base, out, plugin, keys, run, read, said };
}

const isSealed = ({ read }, name, key) => verifyText(read(name), JSON.parse(read(`${name}.sig`)), [publicKeyOf(key)]) !== null;

test("the list and the packages are signed with the key for the list", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  const index = all.run(NOW, { releases: { "@fuyu/tea": { urgent: true, notes: { zh: "好", en: "good" } } } });
  assert.ok(isSealed(all, "index.v4.json", all.keys.indexKey) && !isSealed(all, "index.v4.json", all.keys.revocationKey));
  assert.ok(isSealed(all, "revoked.v4.json", all.keys.revocationKey));
  const [release] = index.plugins[0].versions;
  assert.deepEqual([release.icon, release.needs, release.urgent, release.url], ["<svg/>", ["island.page/v2", "timer/v1"], true, "https://example.com/packages/tea-1.0.0.fuyu"]);
  const bytes = readFileSync(join(all.out, "packages", "tea-1.0.0.fuyu"));
  assert.deepEqual([sha256Hex(bytes), bytes.length], [release.sha256, release.size]);
  const files = readZip(bytes, { maxFiles: 10, maxUnpackedBytes: 10_000 });
  const signature = JSON.parse(files.find((file) => file.path === "fuyu-signature.json").data);
  const digest = packageDigest(files);
  assert.ok(verifyDigestSignature(signature.signatures[0], { role: "market", name: "@fuyu/tea", version: "1.0.0", digest }, [publicKeyOf(all.keys.indexKey)]));
});

test("every run counts up, keeps older versions and never swaps a published one", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  const first = all.run(NOW);
  const same = all.run(NOW + DAY);
  assert.deepEqual([first.serial, same.serial], [1, 2]);
  assert.deepEqual(same.plugins, first.plugins);
  assert.equal(Date.parse(same.expires), NOW + 8 * DAY);
  all.plugin("1.0.0", "other code");
  assert.deepEqual(all.run(NOW).plugins, first.plugins);
  assert.match(all.said.at(-1), /先改版本号/);
  all.plugin("1.1.0", "other code");
  const versions = all.run(NOW).plugins[0].versions.map((one) => one.version);
  assert.deepEqual(versions, ["1.1.0", "1.0.0"]);
  assert.equal(readdirSync(join(all.out, "packages")).length, 2);
});

test("one key for both lists is refused", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  assert.throws(() => all.run(NOW, { revocationKey: all.keys.indexKey }), /两把钥匙/);
});

test("the key for withdrawals can stay at home", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  assert.throws(() => all.run(NOW, { revocationKey: undefined }), /第一次要给/);
  all.run(NOW);
  assert.throws(() => all.run(NOW, { revocationKey: undefined, indexKey: all.keys.revocationKey }), /两把钥匙/);
  revoke({ out: all.out, revocationKey: all.keys.revocationKey, othersNeed: "0.6.0", now: NOW });
  assert.equal(JSON.parse(all.read("index.v4.json")).revokedSerial, 1);
  assert.equal(all.run(NOW, { revocationKey: undefined }).revokedSerial, 2);
});

test("withdrawing a version is added to and never taken out of the list", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  all.run(NOW);
  const entry = { id: "one", name: "@fuyu/tea", version: "1.0.0", level: "disable", reason: { zh: "坏", en: "bad" } };
  const change = (more) => revoke({ out: all.out, ...all.keys, now: NOW, ...more });
  change({ add: entry });
  assert.equal(JSON.parse(all.read("index.v4.json")).revokedSerial, 2);
  assert.throws(() => change({ add: entry }), /用过了/);
  assert.throws(() => change({ takeBack: "two" }), /没有撤下过/);
  const last = change({ takeBack: "one", othersNeed: "0.6.0" });
  assert.deepEqual([last.entries.length, last.withdrawn, last.othersNeed, last.serial], [1, [{ id: "one" }], "0.6.0", 3]);
  assert.ok(isSealed(all, "revoked.v4.json", all.keys.revocationKey) && isSealed(all, "index.v4.json", all.keys.indexKey));
});

test("the pretend market serves its folder, goes on where a download stopped and nothing outside", async (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  all.run(NOW);
  testKeys(join(all.base, "keys"), "http://127.0.0.1:1");
  const server = await serve(all.out, 0, () => {});
  t.after(() => server.close());
  const ask = (path, headers) => fetch(`http://127.0.0.1:${server.address().port}${path}`, { headers });
  const whole = await (await ask("/index.v4.json")).text();
  const rest = await ask("/index.v4.json", { range: "bytes=10-" });
  assert.deepEqual([rest.status, await rest.text()], [206, whole.slice(10)]);
  assert.equal((await ask("/..%2fkeys%2fmarket.json")).status, 404);
  assert.equal((await ask("/nothing")).status, 404);
});

test("needs holds only what the main program offers, and a name nobody knows is told", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  const manifest = join(all.base, "plugins", "tea", "plugin.toml");
  writeFileSync(manifest, readFileSync(manifest, "utf8").replace('uses = ["timer/v1"]', 'uses = ["timer/v1", "search.source/v1", "ai/v1", "nett/v1"]'));
  const [release] = all.run(NOW).plugins[0].versions;
  assert.deepEqual(release.needs, ["island.page/v2", "timer/v1"]);
  const strangers = all.said.filter((line) => line.includes("认不出"));
  assert.equal(strangers.length, 1);
  assert.match(strangers[0], /@fuyu\/tea .*nett\/v1/);
});

test("what a plugin belongs to, brings along and wants from others is copied into the list", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  const manifest = join(all.base, "plugins", "tea", "plugin.toml");
  const plain = readFileSync(manifest, "utf8");
  const bare = all.run(NOW).plugins[0].versions[0];
  for (const key of ["partOf", "parts", "requires", "betterWith"]) assert.equal(bare[key], undefined);
  const wants = '[[better_with]]\nservice = "ai/v1"\nzh = "推荐茶叶"\nen = "Suggests a tea"\n';
  writeFileSync(manifest, `parts = ["@fuyu/cup"]\nrequires = ["media/v1"]\n${plain.replace('version = "1.0.0"', 'version = "1.1.0"')}${wants}`);
  const [release] = all.run(NOW).plugins[0].versions;
  assert.deepEqual(release.parts, ["@fuyu/cup"]);
  assert.deepEqual(release.requires, ["media/v1"]);
  assert.deepEqual(release.betterWith, [{ service: "ai/v1", zh: "推荐茶叶", en: "Suggests a tea" }]);
});

test("a window with a page of its own is told, with the memory someone measured", (t) => {
  const all = bench(t);
  all.plugin("1.0.0");
  const manifest = join(all.base, "plugins", "tea", "plugin.toml");
  const plain = readFileSync(manifest, "utf8");
  assert.equal(all.run(NOW).plugins[0].versions[0].nativePage, undefined);
  const point = '\n[[points]]\nkind = "plugin-window/v1"\nid = "board"\ntitle = { zh = "板", en = "Board" }\nnative_page = "assets/native-page/main.js"\nnsh = "0.12.0"\n';
  writeFileSync(manifest, plain.replace('version = "1.0.0"', 'version = "1.1.0"') + point);
  const [release] = all.run(NOW).plugins[0].versions;
  assert.deepEqual([release.version, release.nativePage, release.webWindow], ["1.1.0", {}, undefined]);
});
