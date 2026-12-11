import assert from "node:assert/strict";
import { test } from "node:test";
import { readState } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { createMarketWorld } from "./market-v3-fixtures.mjs";

const NAME = "@someone/clock";

async function world(versions) {
  const w = createMarketWorld("market-beta-");
  w.putIndex(1, [{ name: NAME, versions: versions.map((item) => w.version({ name: NAME, ...item })) }]);
  w.putRevoked(1, []);
  await w.market.refresh({ autoUpdate: false });
  return w;
}

const entry = async (w) => (await w.market.catalog()).plugins.find((item) => item.name === NAME);

test("a plugin with a beta build offers it only after the user subscribes, and installs it then", async () => {
  const w = await world([{ version: "1.0.0", daysAgo: 20 }, { version: "1.1.0-beta.1", daysAgo: 10 }]);
  try {
    let plugin = await entry(w);
    assert.deepEqual(plugin.beta, { subscribed: false, available: "1.1.0-beta.1" });
    assert.equal(plugin.install.version, "1.0.0");
    await w.market.setBeta({ name: NAME, enabled: true });
    assert.equal(readState(w.dataDir).beta[NAME], true);
    plugin = await entry(w);
    assert.deepEqual(plugin.beta, { subscribed: true, available: "1.1.0-beta.1" });
    assert.equal(plugin.install.version, "1.1.0-beta.1");
    const installed = await w.market.installMarket({ name: NAME });
    assert.equal(installed.version, "1.1.0-beta.1");
  } finally {
    w.cleanup();
  }
});

test("subscribing to one plugin's beta does not change another plugin's channel", async () => {
  const w = createMarketWorld("market-beta-two-");
  try {
    const other = "@someone/notes";
    w.putIndex(1, [
      { name: NAME, versions: [w.version({ name: NAME, version: "1.0.0", daysAgo: 20 }), w.version({ name: NAME, version: "1.1.0-beta.1", daysAgo: 10 })] },
      { name: other, versions: [w.version({ name: other, version: "2.0.0", daysAgo: 20 }), w.version({ name: other, version: "2.1.0-beta.1", daysAgo: 10 })] },
    ]);
    w.putRevoked(1, []);
    await w.market.refresh({ autoUpdate: false });
    await w.market.setBeta({ name: NAME, enabled: true });
    const plugins = (await w.market.catalog()).plugins;
    assert.equal(plugins.find((item) => item.name === NAME).install.version, "1.1.0-beta.1");
    assert.equal(plugins.find((item) => item.name === other).install.version, "2.0.0");
  } finally {
    w.cleanup();
  }
});

test("unsubscribing puts the plugin back on stable and a plugin without a beta reports none", async () => {
  const w = await world([{ version: "1.0.0", daysAgo: 20 }]);
  try {
    assert.deepEqual((await entry(w)).beta, { subscribed: false, available: null });
    await w.market.setBeta({ name: NAME, enabled: true });
    assert.deepEqual((await entry(w)).beta, { subscribed: true, available: null });
    await w.market.setBeta({ name: NAME, enabled: false });
    assert.deepEqual(readState(w.dataDir).beta, {});
    await assert.rejects(w.market.setBeta({ name: NAME }), { code: "bad-params" });
  } finally {
    w.cleanup();
  }
});

test("a beta older than the stable version is not offered", async () => {
  const w = await world([{ version: "1.2.0", daysAgo: 20 }, { version: "1.1.0-beta.1", daysAgo: 30 }]);
  try {
    assert.equal((await entry(w)).beta.available, null);
  } finally {
    w.cleanup();
  }
});

test("details of a subscribed plugin point at the beta as the newest version", async () => {
  const w = await world([{ version: "1.0.0", daysAgo: 20 }, { version: "1.1.0-beta.1", daysAgo: 10 }]);
  try {
    assert.equal((await w.market.details({ name: NAME })).latestVersion, "1.0.0");
    await w.market.setBeta({ name: NAME, enabled: true });
    assert.equal((await w.market.details({ name: NAME })).latestVersion, "1.1.0-beta.1");
  } finally {
    w.cleanup();
  }
});
