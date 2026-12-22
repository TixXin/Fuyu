import assert from "node:assert/strict";
import { test } from "node:test";
import { readState } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { MIRROR_PREFIXES } from "../../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { DAY, createMarketWorld, textRes } from "./market-v3-fixtures.mjs";
import { makeTeam } from "./market-v3-team-fixtures.mjs";

const CLOCK = "@someone/clock";
const TEAM_CLOCK = "@acme/clock";
const HOUR = DAY / 24;
const versionOf = (snapshot, name) => snapshot.installed.find((item) => item.id === name)?.version;

async function installedWorld(prefix) {
  const world = createMarketWorld(prefix);
  const old = world.version({ name: CLOCK, version: "1.0.0" });
  const next = world.version({ name: CLOCK, version: "1.1.0" });
  world.putIndex(1, [{ name: CLOCK, versions: [old] }]);
  world.putRevoked(1, []);
  await world.market.refresh();
  await world.market.installMarket({ name: CLOCK });
  const publish = (serial) => world.putIndex(serial, [{ name: CLOCK, versions: [old, next] }]);
  return { world, publish };
}

test("automatic updates wait while the revocation list cannot be fetched, and resume with the next good one", async () => {
  const { world, publish } = await installedWorld("fuyu-pause-network-");
  try {
    world.failRevoked();
    publish(2);
    assert.equal(versionOf(await world.market.refresh(), CLOCK), "1.0.0");
    assert.equal(versionOf(await world.market.autoUpdate(), CLOCK), "1.0.0", "the cached index does not get around the pause");

    world.putRevoked(2, []);
    publish(3);
    const resumed = await world.market.refresh();
    assert.equal(versionOf(resumed, CLOCK), "1.1.0");
    assert.equal(resumed.revocationWarning, null);
    assert.equal(readState(world.dataDir).revocationWarningSince, null);
  } finally {
    world.cleanup();
  }
});

test("updating by hand still works while automatic updates are paused", async () => {
  const { world, publish } = await installedWorld("fuyu-pause-manual-");
  try {
    world.failRevoked();
    publish(2);
    await world.market.refresh();
    await world.market.installMarket({ name: CLOCK });
    assert.equal(versionOf(await world.market.catalog(), CLOCK), "1.1.0");
  } finally {
    world.cleanup();
  }
});

test("a list that fails verification, has expired or disappeared pauses automatic updates too", async () => {
  const breakList = {
    "bad-signature": (world) => world.putRevoked(2, [], { signer: world.otherKey() }),
    expired: (world) => world.putRevoked(2, [], { generatedAt: world.clock.now - 100 * DAY, expires: world.clock.now - DAY }),
    network: (world) => world.routes.set("https://market.example/revoked.v3.json", () => textRes("", 404)),
  };
  for (const [warning, apply] of Object.entries(breakList)) {
    const { world, publish } = await installedWorld(`fuyu-pause-${warning}-`);
    try {
      apply(world);
      publish(2);
      const snapshot = await world.market.refresh();
      assert.equal(snapshot.revocationWarning, warning);
      assert.equal(versionOf(snapshot, CLOCK), "1.0.0", warning);
    } finally {
      world.cleanup();
    }
  }
});

test("a short outage says nothing; one that lasts a day is reported once, with the time it began", async () => {
  const { world, publish } = await installedWorld("fuyu-pause-quiet-");
  try {
    world.failRevoked();
    publish(2);
    const began = world.clock.now;
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused, []);
    world.clock.now += 23 * HOUR;
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused, []);
    world.clock.now += HOUR;
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused, [{ id: "official", name: "official", reason: "network", since: began }]);

    world.putRevoked(2, []);
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused, []);
    world.failRevoked();
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused, [], "a new outage starts its own day");
  } finally {
    world.cleanup();
  }
});

test("a list that fails verification is reported at once, but only when a plugin comes from that source", async () => {
  const { world, publish } = await installedWorld("fuyu-pause-verify-");
  const empty = createMarketWorld("fuyu-pause-empty-");
  try {
    world.putRevoked(2, [], { signer: world.otherKey() });
    publish(2);
    assert.deepEqual((await world.market.refresh()).autoUpdatePaused.map((item) => item.reason), ["bad-signature"]);

    empty.putIndex(1, []);
    empty.putRevoked(1, [], { signer: empty.otherKey() });
    const unused = await empty.market.refresh();
    assert.equal(unused.revocationWarning, "bad-signature");
    assert.deepEqual(unused.autoUpdatePaused, []);
  } finally {
    world.cleanup();
    empty.cleanup();
  }
});

test("each source pauses on its own", async () => {
  const { world, publish } = await installedWorld("fuyu-pause-team-");
  try {
    const team = makeTeam(world);
    const old = world.version({ name: TEAM_CLOCK, version: "1.0.0" });
    const next = world.version({ name: TEAM_CLOCK, version: "1.1.0" });
    team.publish(1, [{ name: TEAM_CLOCK, versions: [old] }]);
    team.revoke(1, []);
    await team.add();
    await world.market.installMarket({ name: TEAM_CLOCK, source: team.id });

    team.publish(2, [{ name: TEAM_CLOCK, versions: [old, next] }]);
    world.routes.set("https://acme.example/revoked.v3.json", () => textRes("", 503));
    publish(2);
    const teamPaused = await world.market.refresh();
    assert.deepEqual([versionOf(teamPaused, CLOCK), versionOf(teamPaused, TEAM_CLOCK)], ["1.1.0", "1.0.0"]);

    team.revoke(2, []);
    world.failRevoked();
    const officialPaused = await world.market.refresh();
    assert.equal(officialPaused.revocationWarning, "network");
    assert.equal(versionOf(officialPaused, TEAM_CLOCK), "1.1.0");
  } finally {
    world.cleanup();
  }
});

const GITHUB = "https://raw.githubusercontent.com/someone/market/main/";
const REVOKED = `${GITHUB}revoked.v3.json`;

async function mirroredWorld(prefix) {
  const world = createMarketWorld(prefix, { indexUrl: `${GITHUB}index.v3.json`, revokedUrl: REVOKED });
  const old = world.version({ name: CLOCK, version: "1.0.0" });
  const next = world.version({ name: CLOCK, version: "1.1.0" });
  const listAt = (url) => [world.routes.get(url), world.routes.get(`${url}.sig`)];
  const serve = (prefixOf, [list, signature]) => {
    world.routes.set(`${prefixOf}${REVOKED}`, list);
    world.routes.set(`${prefixOf}${REVOKED}.sig`, signature);
  };
  world.putIndex(1, [{ name: CLOCK, versions: [old] }]);
  world.putRevoked(1, []);
  const outdated = listAt(REVOKED);
  await world.market.refresh();
  await world.market.installMarket({ name: CLOCK });
  world.putRevoked(2, []);
  const current = listAt(REVOKED);
  world.putIndex(2, [{ name: CLOCK, versions: [old, next] }], { revokedSerial: 2 });
  return { world, serve, outdated, current };
}

test("a source that still serves an outdated list is passed over for one that has the current list", async () => {
  const { world, serve, outdated, current } = await mirroredWorld("fuyu-pause-stale-mirror-");
  try {
    serve("", outdated);
    serve(MIRROR_PREFIXES[0], outdated);
    serve(MIRROR_PREFIXES[1], current);
    const snapshot = await world.market.refresh();
    assert.equal(snapshot.revocationWarning, null);
    assert.equal(readState(world.dataDir).revocations.serial, 2);
    assert.equal(versionOf(snapshot, CLOCK), "1.1.0");
  } finally {
    world.cleanup();
  }
});

test("updates pause only when every source is behind the index, and one that is down does not change the reason", async () => {
  const { world, serve, outdated } = await mirroredWorld("fuyu-pause-all-stale-");
  try {
    serve("", outdated);
    for (const prefix of MIRROR_PREFIXES) serve(prefix, outdated);
    serve(MIRROR_PREFIXES[0], [() => textRes("", 503), () => textRes("", 503)]);
    const snapshot = await world.market.refresh();
    assert.equal(snapshot.revocationWarning, "behind");
    assert.equal(versionOf(snapshot, CLOCK), "1.0.0");
  } finally {
    world.cleanup();
  }
});

test("a list that is newer than the saved one is kept even when it is still behind the index", async () => {
  const { world, serve, outdated, current } = await mirroredWorld("fuyu-pause-partly-stale-");
  try {
    world.putIndex(3, [{ name: CLOCK, versions: [world.version({ name: CLOCK, version: "1.0.0" })] }], { revokedSerial: 3 });
    for (const prefix of MIRROR_PREFIXES) serve(prefix, outdated);
    serve("", current);
    assert.equal((await world.market.refresh()).revocationWarning, "behind");
    assert.equal(readState(world.dataDir).revocations.serial, 2);
  } finally {
    world.cleanup();
  }
});
