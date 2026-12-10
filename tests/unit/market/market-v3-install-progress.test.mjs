import assert from "node:assert/strict";
import { test } from "node:test";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { createMarketWorld, textRes } from "./market-v3-fixtures.mjs";

test("installing a market plugin reports download bytes against the index size, then install, then start", async () => {
  const world = createMarketWorld("fuyu-market-progress-");
  try {
    const entry = world.version({ name: "@someone/clock", version: "1.0.0" });
    const zip = Buffer.from(await (await world.routes.get(entry.url)()).arrayBuffer());
    world.routes.set(entry.url, () => new Response(zip));
    world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
    const events = [];
    const market = createMarketService({ ...world.options, onInstallProgress: (event) => events.push(event) });
    await market.refresh({ autoUpdate: false });
    await market.installMarket({ name: "@someone/clock" });

    assert.ok(events.length >= 4);
    for (const event of events) {
      assert.deepEqual({ name: event.name, plugin: event.plugin, version: event.version, step: event.step, steps: event.steps }, { name: "@someone/clock", plugin: "@someone/clock", version: "1.0.0", step: 1, steps: 1 });
    }
    const downloads = events.filter((event) => event.phase === "download");
    assert.deepEqual([downloads[0].received, downloads.at(-1).received], [0, zip.length]);
    assert.ok(downloads.every((event) => event.total === entry.size));
    assert.deepEqual(events.slice(downloads.length).map((event) => event.phase), ["install", "start"]);
  } finally {
    world.cleanup();
  }
});

test("a progress listener that throws does not break the install", async () => {
  const world = createMarketWorld("fuyu-market-progress-throw-");
  try {
    world.putIndex(1, [{ name: "@someone/clock", versions: [world.version({ name: "@someone/clock", version: "1.0.0" })] }]);
    const market = createMarketService({ ...world.options, onInstallProgress: () => { throw new Error("listener broke"); } });
    await market.refresh({ autoUpdate: false });
    assert.equal((await market.installMarket({ name: "@someone/clock" })).version, "1.0.0");
  } finally {
    world.cleanup();
  }
});

test("details of an installed plugin that is behind the market fetches the newer changelog from GitHub instead of the installed copy", async () => {
  const world = createMarketWorld("fuyu-market-behind-docs-");
  try {
    const v100 = world.version({ name: "@someone/clock", version: "1.0.0" });
    world.putIndex(1, [{ name: "@someone/clock", versions: [v100] }]);
    await world.market.refresh({ autoUpdate: false });
    await world.market.installMarket({ name: "@someone/clock" });

    const v110 = world.version({ name: "@someone/clock", version: "1.1.0" });
    world.putIndex(2, [{ name: "@someone/clock", versions: [v100, v110] }]);
    await world.market.refresh({ autoUpdate: false });
    const changelogUrl = `https://raw.githubusercontent.com/someone/clock/${v110.commit}/CHANGELOG.md`;
    world.routes.set(changelogUrl, () => textRes("## 1.1.0\n\n- New\n\n## 1.0.0\n\n- First\n"));

    const behind = await world.market.details({ name: "@someone/clock", locale: "en" });
    assert.equal(behind.installedVersion, "1.0.0");
    assert.equal(behind.changelog, "## 1.1.0\n\n- New\n\n## 1.0.0\n\n- First\n");

    world.routes.delete(changelogUrl);
    assert.equal((await world.market.details({ name: "@someone/clock", locale: "en" })).changelog, null);
  } finally {
    world.cleanup();
  }
});
