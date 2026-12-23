import assert from "node:assert/strict";
import { test } from "node:test";
import { DIRECT, MIRROR_PREFIXES } from "../../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { readState } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { createMarketWorld } from "./market-v3-fixtures.mjs";

const INDEX = "https://raw.githubusercontent.com/someone/market/main/index.v3.json";
const REVOKED = "https://raw.githubusercontent.com/someone/market/main/revoked.v3.json";

test("a mirror that is quick with an older catalog or revocation list than the saved one waits for GitHub's newer one", async () => {
  const world = createMarketWorld("fuyu-mirror-older-", { indexUrl: INDEX, revokedUrl: REVOKED });
  const signed = [INDEX, `${INDEX}.sig`, REVOKED, `${REVOKED}.sig`];
  try {
    const old = world.version({ version: "1.0.0" });
    world.putIndex(4, [{ name: "@someone/clock", versions: [old] }]);
    world.putRevoked(4, []);
    for (const url of signed) for (const mirror of MIRROR_PREFIXES) world.routes.set(`${mirror}${url}`, world.routes.get(url));
    const next = world.version({ version: "1.1.0" });
    world.putIndex(5, [{ name: "@someone/clock", versions: [old, next] }]);
    world.putRevoked(5, []);
    assert.equal((await world.market.refresh()).revocationWarning, null);
    assert.equal(readState(world.dataDir).lastIndexSerial, 5);

    world.putIndex(6, [{ name: "@someone/clock", versions: [old, next] }]);
    world.putRevoked(6, []);
    const late = new Set();
    for (const url of signed) {
      const answer = world.routes.get(url);
      world.routes.set(url, async () => {
        late.add(url);
        await new Promise((resolve) => setTimeout(resolve, 2300));
        return answer();
      });
    }
    const snapshot = await world.market.refresh();
    const state = readState(world.dataDir);
    assert.equal(late.size, signed.length);
    assert.equal(state.lastIndexSerial, 6);
    assert.equal(state.revocations.serial, 6);
    assert.equal(snapshot.revocationWarning, null);
    assert.equal(snapshot.lastSource.name, DIRECT);
  } finally {
    world.cleanup();
  }
});
