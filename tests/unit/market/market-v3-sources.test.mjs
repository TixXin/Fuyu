import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { readYmlEntries } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { writeInstalledToYml } from "../../../packages/plugin-cli/src/installer.mjs";
import { restrictedEntry } from "../../../packages/plugin-base/src/host/peer.mjs";
import { createMarketWorld, makeKey } from "./market-v3-fixtures.mjs";
import { makeTeam } from "./market-v3-team-fixtures.mjs";

const versionOnDisk = (world, name) => JSON.parse(readFileSync(join(world.root, "packages", ...name.split("/"), "package.json"), "utf8")).version;
const sourceIds = (snapshot) => snapshot.sources.map((source) => source.id);

const reason = { "zh-CN": "有问题", en: "Problem" };

test("a team source needs https addresses, a key and a confirmed fingerprint before it is added", async () => {
  const world = createMarketWorld("fuyu-market-source-input-");
  try {
    const team = makeTeam(world);
    await assert.rejects(world.market.inspectSource(team.input({ indexUrl: "http://acme.example/index.v3.json" })), { code: "source-insecure" });
    await assert.rejects(world.market.inspectSource(team.input({ revokedUrl: "http://acme.example/revoked.v3.json" })), { code: "source-insecure" });
    await assert.rejects(world.market.inspectSource(team.input({ indexUrl: "ftp://acme.example/index.v3.json" })), { code: "source-insecure" });
    await assert.rejects(world.market.inspectSource(team.input({ indexUrl: "https://user:pass@acme.example/index.v3.json" })), { code: "bad-params" });
    await assert.rejects(world.market.inspectSource(team.input({ indexUrl: "https://acme.example/index.v3.json?token=1" })), { code: "bad-params" });
    await assert.rejects(world.market.inspectSource(team.input({ indexPublicKey: "not a key" })), { code: "bad-params" });
    await assert.rejects(world.market.inspectSource(team.input({ revocationPublicKey: undefined })), { code: "bad-params" });
    await assert.rejects(world.market.inspectSource(team.input({ name: "Fuyu Official" })), { code: "bad-params" });
    await assert.rejects(world.market.inspectSource(team.input({ revocationPublicKey: team.indexKey.entry.publicKey })), { code: "bad-trust" });

    const inspected = await world.market.inspectSource(team.input());
    assert.equal(inspected.id, team.id);
    assert.equal(inspected.index.keyId, team.indexKey.entry.keyId);
    assert.match(inspected.index.fingerprint, /^[0-9a-f]{4}( [0-9a-f]{4}){3}$/);
    assert.deepEqual(sourceIds(await world.market.catalog()), ["official"]);

    team.publish(1, []);
    await assert.rejects(world.market.addSource(team.input()), { code: "source-unconfirmed" });
    await assert.rejects(world.market.addSource({ ...team.input(), confirmKeyId: "0000000000000000" }), { code: "source-unconfirmed" });
    assert.deepEqual(sourceIds(await world.market.catalog()), ["official"]);
    assert.equal(existsSync(join(world.dataDir, "market-sources.json")), false);

    await team.add();
    assert.deepEqual(sourceIds(await world.market.catalog()), ["official", team.id]);
    await assert.rejects(team.add(), { code: "source-duplicate" });
  } finally {
    world.cleanup();
  }
});

test("a key that already belongs to the official market or to another source cannot be a team key", async () => {
  const world = createMarketWorld("fuyu-market-source-keys-");
  try {
    const team = makeTeam(world);
    const other = makeTeam(world, { host: "other", name: "Other" });
    for (const entry of [world.options.trust.index[0], world.options.trust.revocation[0]]) {
      await assert.rejects(world.market.inspectSource(team.input({ indexPublicKey: entry.publicKey })), { code: "source-untrusted" });
    }
    await assert.rejects(world.market.inspectSource(team.input({ revocationPublicKey: world.options.trust.index[0].publicKey })), { code: "source-untrusted" });
    team.publish(1, []);
    await team.add();
    await assert.rejects(world.market.inspectSource(other.input({ indexPublicKey: team.indexKey.entry.publicKey })), { code: "source-duplicate" });
    await assert.rejects(world.market.inspectSource(other.input({ revocationPublicKey: team.revokeKey.entry.publicKey })), { code: "source-untrusted" });
  } finally {
    world.cleanup();
  }
});

test("a source whose index is signed with another key is not added, and one that turns bad later is not loaded", async () => {
  const world = createMarketWorld("fuyu-market-source-signature-");
  try {
    world.putIndex(1, []);
    await world.market.refresh();
    const team = makeTeam(world);
    const clock = world.version({ name: "@acme/clock", version: "1.0.0" });
    team.publish(1, [{ name: "@acme/clock", versions: [clock] }], { signer: makeKey() });
    await assert.rejects(team.add(), { code: "bad-signature" });
    assert.deepEqual(sourceIds(await world.market.catalog()), ["official"]);
    assert.equal(existsSync(join(world.dataDir, "sources", team.id)), false);

    team.publish(1, [{ name: "@acme/clock", versions: [clock] }]);
    await team.add();
    const loaded = await world.market.catalog();
    assert.deepEqual(loaded.plugins.map((plugin) => plugin.name), ["@acme/clock"]);
    assert.equal(loaded.sources[1].status, "ok");
    assert.equal(loaded.sources[1].pluginCount, 1);

    team.publish(2, [{ name: "@acme/clock", versions: [clock] }], { signer: makeKey() });
    const refreshed = await world.market.refresh();
    assert.deepEqual(refreshed.plugins, []);
    assert.equal(refreshed.sources[1].status, "error");
    assert.equal(refreshed.sources[1].error, "bad-signature");
    assert.equal(refreshed.sources[0].status, "ok");

    team.publish(3, [{ name: "@acme/clock", versions: [clock] }]);
    assert.equal((await world.market.refresh()).sources[1].status, "ok");
    const cached = join(world.dataDir, "sources", team.id, "index.v3.json");
    writeFileSync(cached, readFileSync(cached, "utf8").replace("@acme/clock", "@acme/clack"));
    const tampered = await world.market.catalog();
    assert.deepEqual(tampered.plugins, []);
    assert.equal(tampered.sources[1].status, "error");
  } finally {
    world.cleanup();
  }
});

test("a team index that carries official markers is rejected as a whole", async () => {
  const world = createMarketWorld("fuyu-market-source-official-markers-");
  try {
    const team = makeTeam(world);
    const clock = world.version({ name: "@acme/clock", version: "1.0.0" });
    team.publish(1, [{ name: "@acme/clock", versions: [clock], curation: { tier: "official" } }]);
    await assert.rejects(team.add(), { code: "invalid" });
    team.publish(1, [{ name: "@acme/clock", versions: [clock], publisher: { github: "acme", official: true } }]);
    await assert.rejects(team.add(), { code: "invalid" });
    team.publish(1, [{ name: "@acme/clock", versions: [clock], curation: { tier: "recommended" } }]);
    await team.add();
    const [plugin] = (await world.market.catalog()).plugins;
    assert.equal(plugin.official, false);
    assert.equal(plugin.curation, undefined);
    assert.equal(plugin.stats, undefined);
  } finally {
    world.cleanup();
  }
});

test("a team plugin is listed with its source, always counts as unreviewed, and is pinned to that source when installed", async () => {
  const world = createMarketWorld("fuyu-market-source-install-");
  try {
    world.putIndex(1, []);
    await world.market.refresh();
    const team = makeTeam(world);
    const v100 = world.version({ name: "@acme/clock", version: "1.0.0", daysAgo: 20 });
    team.publish(1, [{ name: "@acme/clock", versions: [v100] }]);
    await team.add();
    const [plugin] = (await world.market.catalog()).plugins;
    assert.deepEqual(plugin.origin, { id: team.id, name: "Acme" });
    assert.equal(plugin.install.confirmation.unreviewed, true);
    assert.deepEqual(plugin.install.confirmation.origin, { id: team.id, name: "Acme" });

    const result = await world.market.installMarket({ name: "@acme/clock" });
    assert.equal(result.confirmation.unreviewed, true);
    assert.deepEqual(result.origin, { id: team.id, name: "Acme" });
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.0.0");
    const ymlRestricted = readYmlEntries(join(world.root, "plugins.yml")).get("@acme/clock");
    assert.equal(ymlRestricted?.source, "market");
    assert.equal(ymlRestricted?.unreviewed, true);
    assert.equal(ymlRestricted?.trusted, false);
    assert.equal(restrictedEntry(ymlRestricted), true);
    assert.equal((await world.market.catalog()).plugins[0].install.confirmation.alreadyTrusted, undefined);

    await world.market.installMarket({ name: "@acme/clock", trusted: true });
    assert.equal(readYmlEntries(join(world.root, "plugins.yml")).get("@acme/clock")?.trusted, false, "only the native trust question grants trust");
    writeInstalledToYml(join(world.root, "plugins.yml"), { id: "@acme/clock", source: "market", unreviewed: true, trusted: true });
    const ymlTrusted = readYmlEntries(join(world.root, "plugins.yml")).get("@acme/clock");
    assert.equal(ymlTrusted?.unreviewed, true);
    assert.equal(ymlTrusted?.trusted, true);
    assert.equal(restrictedEntry(ymlTrusted), false);
    assert.equal((await world.market.catalog()).plugins[0].install.confirmation.alreadyTrusted, true);
    await world.market.setEnabled({ id: "@acme/clock", enabled: false });
    await world.market.setEnabled({ id: "@acme/clock", enabled: true });
    const ymlAfterToggle = readYmlEntries(join(world.root, "plugins.yml")).get("@acme/clock");
    assert.equal(ymlAfterToggle?.unreviewed, true);
    assert.equal(ymlAfterToggle?.trusted, true);
    const state = JSON.parse(readFileSync(join(world.dataDir, "market-state.json"), "utf8"));
    assert.deepEqual(state.pluginSources, { "@acme/clock": { id: team.id, name: "Acme" } });
    const after = await world.market.catalog();
    assert.deepEqual(after.installed[0].origin, { id: team.id, name: "Acme", state: "ok" });

    const v110 = world.version({ name: "@acme/clock", version: "1.1.0", daysAgo: 5 });
    team.publish(2, [{ name: "@acme/clock", versions: [v100, v110] }]);
    const updated = await world.market.refresh();
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.1.0");
    assert.equal(updated.installed[0].version, "1.1.0");
    assert.deepEqual(updated.autoUpdated.plugins.map((item) => item.name), ["@acme/clock"]);

    await world.market.uninstall({ id: "@acme/clock" });
    assert.deepEqual(JSON.parse(readFileSync(join(world.dataDir, "market-state.json"), "utf8")).pluginSources, {});
  } finally {
    world.cleanup();
  }
});

test("a team source cannot offer an official name: the official entry wins and the team entry is ignored", async () => {
  const world = createMarketWorld("fuyu-market-source-official-name-");
  try {
    const official = world.version({ name: "@someone/clock", version: "1.0.0", daysAgo: 20 });
    world.putIndex(1, [{ name: "@someone/clock", versions: [official] }]);
    const team = makeTeam(world);
    const fake = world.version({ name: "@someone/clock", version: "9.0.0", daysAgo: 20, commitSeed: "9" });
    const fuyuScope = world.version({ name: "@fuyu/pomodoro", version: "1.0.0", daysAgo: 20, commitSeed: "8" });
    const fine = world.version({ name: "@acme/clock", version: "1.0.0", daysAgo: 20 });
    team.publish(1, [
      { name: "@someone/clock", versions: [fake] },
      { name: "@fuyu/pomodoro", versions: [fuyuScope] },
      { name: "@acme/clock", versions: [fine] },
    ]);
    await world.market.refresh();
    await team.add();
    const snapshot = await world.market.catalog();
    assert.deepEqual(snapshot.plugins.map((plugin) => plugin.name).sort(), ["@acme/clock", "@someone/clock"]);
    const clock = snapshot.plugins.find((plugin) => plugin.name === "@someone/clock");
    assert.equal(clock.origin, undefined);
    assert.equal(clock.install.version, "1.0.0");
    assert.deepEqual(snapshot.sources[1].ignored, [{ name: "@someone/clock", reason: "official-name" }, { name: "@fuyu/pomodoro", reason: "official-name" }]);
    await assert.rejects(world.market.installMarket({ name: "@someone/clock", source: team.id }), { code: "source-official-name" });
    await assert.rejects(world.market.installMarket({ name: "@fuyu/pomodoro", source: team.id }), { code: "source-official-name" });
    const installed = await world.market.installMarket({ name: "@someone/clock" });
    assert.equal(installed.version, "1.0.0");
    assert.equal(installed.origin, undefined);
  } finally {
    world.cleanup();
  }
});

test("two team sources with the same package name are not auto-picked; the one installed from is pinned and is the only one that updates it", async () => {
  const world = createMarketWorld("fuyu-market-source-conflict-");
  try {
    world.putIndex(1, []);
    await world.market.refresh();
    const first = makeTeam(world, { host: "first", name: "First" });
    const second = makeTeam(world, { host: "second", name: "Second" });
    const a100 = world.version({ name: "@acme/tool", version: "1.0.0", daysAgo: 20, commitSeed: "a" });
    const b100 = world.version({ name: "@acme/tool", version: "1.0.1", daysAgo: 20, commitSeed: "b" });
    first.publish(1, [{ name: "@acme/tool", versions: [a100] }]);
    second.publish(1, [{ name: "@acme/tool", versions: [b100] }]);
    await first.add();
    await second.add();
    const both = await world.market.catalog();
    assert.deepEqual(both.plugins, []);
    assert.deepEqual(both.sources[1].ignored, [{ name: "@acme/tool", reason: "conflict", with: ["Second"] }]);
    assert.deepEqual(both.sources[2].ignored, [{ name: "@acme/tool", reason: "conflict", with: ["First"] }]);
    await assert.rejects(world.market.installMarket({ name: "@acme/tool" }), (error) => error.code === "source-conflict" && error.data.sources.length === 2);

    await world.market.installMarket({ name: "@acme/tool", source: first.id });
    assert.equal(versionOnDisk(world, "@acme/tool"), "1.0.0");
    const pinned = await world.market.catalog();
    assert.deepEqual(pinned.plugins.map((plugin) => plugin.origin.name), ["First"]);
    assert.deepEqual(pinned.sources[2].ignored, [{ name: "@acme/tool", reason: "conflict", with: ["First"] }]);
    await assert.rejects(world.market.installMarket({ name: "@acme/tool", source: second.id }), { code: "source-conflict" });

    const a110 = world.version({ name: "@acme/tool", version: "1.1.0", daysAgo: 5, commitSeed: "c" });
    const b200 = world.version({ name: "@acme/tool", version: "2.0.0", daysAgo: 5, commitSeed: "d" });
    first.publish(2, [{ name: "@acme/tool", versions: [a100, a110] }]);
    second.publish(2, [{ name: "@acme/tool", versions: [b100, b200] }]);
    await world.market.refresh();
    assert.equal(versionOnDisk(world, "@acme/tool"), "1.1.0");
  } finally {
    world.cleanup();
  }
});

test("a plugin installed from a team source is not offered from the official market once that market takes the name", async () => {
  const world = createMarketWorld("fuyu-market-source-pin-");
  try {
    world.putIndex(1, []);
    await world.market.refresh();
    const team = makeTeam(world);
    const mine = world.version({ name: "@acme/clock", version: "1.0.0", daysAgo: 20, commitSeed: "a" });
    team.publish(1, [{ name: "@acme/clock", versions: [mine] }]);
    await team.add();
    await world.market.installMarket({ name: "@acme/clock" });

    const official = world.version({ name: "@acme/clock", version: "3.0.0", daysAgo: 20, commitSeed: "e" });
    world.putIndex(2, [{ name: "@acme/clock", versions: [official] }]);
    const snapshot = await world.market.refresh();
    const [plugin] = snapshot.plugins;
    assert.equal(plugin.origin, undefined);
    assert.deepEqual(plugin.sourceMismatch.pinned, { id: team.id, name: "Acme" });
    assert.equal(plugin.install, null);
    assert.equal(plugin.autoUpdate, null);
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.0.0");
    await assert.rejects(world.market.installMarket({ name: "@acme/clock" }), (error) => error.code === "source-conflict" && error.data.pinned.id === team.id);

    await world.market.uninstall({ id: "@acme/clock" });
    await world.market.installMarket({ name: "@acme/clock" });
    assert.equal(versionOnDisk(world, "@acme/clock"), "3.0.0");
  } finally {
    world.cleanup();
  }
});

test("removing a source keeps what was installed from it, stops its updates and keeps the name pinned", async () => {
  const world = createMarketWorld("fuyu-market-source-remove-");
  try {
    world.putIndex(1, []);
    await world.market.refresh();
    const team = makeTeam(world);
    const v100 = world.version({ name: "@acme/clock", version: "1.0.0", daysAgo: 20 });
    team.publish(1, [{ name: "@acme/clock", versions: [v100] }]);
    await team.add();
    await world.market.installMarket({ name: "@acme/clock" });

    const removed = await world.market.removeSource({ id: team.id });
    assert.deepEqual(removed, { id: team.id, removed: true, installed: ["@acme/clock"] });
    assert.equal(existsSync(join(world.dataDir, "sources", team.id)), false);
    assert.deepEqual(JSON.parse(readFileSync(join(world.dataDir, "market-sources.json"), "utf8")).sources, []);

    const snapshot = await world.market.catalog();
    assert.deepEqual(sourceIds(snapshot), ["official"]);
    assert.deepEqual(snapshot.plugins, []);
    assert.equal(snapshot.installed.length, 1);
    assert.equal(snapshot.installed[0].enabled, true);
    assert.deepEqual(snapshot.installed[0].origin, { id: team.id, name: "Acme", state: "removed" });
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.0.0");

    const v110 = world.version({ name: "@acme/clock", version: "1.1.0", daysAgo: 5 });
    team.publish(2, [{ name: "@acme/clock", versions: [v100, v110] }]);
    await world.market.refresh();
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.0.0");

    const official = world.version({ name: "@acme/clock", version: "3.0.0", daysAgo: 20, commitSeed: "e" });
    world.putIndex(2, [{ name: "@acme/clock", versions: [official] }]);
    await world.market.refresh();
    await assert.rejects(world.market.installMarket({ name: "@acme/clock" }), { code: "source-conflict" });
    assert.equal(versionOnDisk(world, "@acme/clock"), "1.0.0");
    await assert.rejects(world.market.removeSource({ id: team.id }), { code: "not-found" });
  } finally {
    world.cleanup();
  }
});

test("a team source's own revocation list can disable what came from it, and nothing else", async () => {
  const world = createMarketWorld("fuyu-market-source-revoked-");
  try {
    const official = world.version({ name: "@someone/clock", version: "1.0.0", daysAgo: 20 });
    world.putIndex(1, [{ name: "@someone/clock", versions: [official] }]);
    await world.market.refresh();
    await world.market.installMarket({ name: "@someone/clock" });
    const team = makeTeam(world);
    const v100 = world.version({ name: "@acme/clock", version: "1.0.0", daysAgo: 20 });
    team.publish(1, [{ name: "@acme/clock", versions: [v100] }]);
    team.revoke(1, []);
    await team.add();
    await world.market.installMarket({ name: "@acme/clock" });

    team.revoke(2, [
      { id: "r-1", name: "@acme/clock", version: "1.0.0", level: "disable", reason },
      { id: "r-2", name: "@someone/clock", version: "*", level: "disable", reason },
    ]);
    const snapshot = await world.market.refresh();
    const byId = new Map(snapshot.installed.map((item) => [item.id, item]));
    assert.equal(byId.get("@acme/clock").enabled, false);
    assert.equal(byId.get("@acme/clock").revocation.level, "disable");
    assert.equal(byId.get("@someone/clock").enabled, true);
    assert.equal(byId.get("@someone/clock").revocation, null);
    await assert.rejects(world.market.setEnabled({ id: "@acme/clock", enabled: true }), { code: "revoked" });
  } finally {
    world.cleanup();
  }
});

test("team source downloads never go through the GitHub mirrors", async () => {
  const world = createMarketWorld("fuyu-market-source-mirrors-");
  try {
    const team = makeTeam(world, { host: "raw.githubusercontent.com", name: "Acme" });
    const seen = [];
    const down = createMarketService({
      ...world.options,
      fetchImpl: async (url) => {
        seen.push(String(url));
        throw new Error("offline");
      },
    });
    team.publish(1, []);
    const source = { ...team.input({ indexUrl: "https://raw.githubusercontent.com/acme/plugins/main/index.v3.json" }), confirmKeyId: team.indexKey.entry.keyId };
    const added = await down.addSource(source);
    assert.equal(added.loaded, false);
    assert.ok(seen.length > 0);
    assert.ok(seen.every((url) => url.startsWith("https://raw.githubusercontent.com/")), seen.join("\n"));
    const snapshot = await down.catalog();
    assert.equal(snapshot.sources[1].status, "error");
    assert.equal(snapshot.sources[1].error, "network");
  } finally {
    world.cleanup();
  }
});

test("a source edited to http in the config file is dropped when read", async () => {
  const world = createMarketWorld("fuyu-market-source-file-");
  try {
    const team = makeTeam(world);
    team.publish(1, []);
    await team.add();
    const file = join(world.dataDir, "market-sources.json");
    const body = JSON.parse(readFileSync(file, "utf8"));
    body.sources[0].indexUrl = body.sources[0].indexUrl.replace("https://", "http://");
    writeFileSync(file, JSON.stringify(body));
    assert.deepEqual(sourceIds(await world.market.catalog()), ["official"]);
  } finally {
    world.cleanup();
  }
});
