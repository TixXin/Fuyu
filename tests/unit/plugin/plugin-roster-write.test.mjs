import assert from "node:assert/strict";
import { test } from "node:test";
import { applyRosterConfig } from "../../../src/desktop/ui/windows/settings/pluginRosterModel.ts";

const weather = (config) => ({ id: "@fuyu/weather", source: "market", enabled: true, config });

function storedPlugin(values, refuses) {
  const stored = { schema: { properties: Object.fromEntries(Object.keys(values).map((key) => [key, {}])) }, values, hasSecrets: false };
  const seen = [];
  return {
    stored,
    seen,
    clients: {
      getConfig: async () => structuredClone(stored),
      setConfig: async (_id, patch) => {
        if (Object.keys(patch).some((key) => refuses.includes(key))) throw new Error("not accepted");
        stored.values = { ...stored.values, ...patch };
        seen.push(structuredClone(stored.values));
      },
    },
  };
}

test("lists that go together by position are never left with a key beside another server", async () => {
  const values = { servers: ["a.example", "b.example"], accounts: [{ name: "w", token: "TW" }, { name: "h", token: "TH" }], city: "Paris" };
  const theirs = weather({ servers: ["b.example", "a.example"], accounts: [{ name: "h" }, { name: "w" }], city: "Rome" });
  const pairs = (config) => config.accounts.map((account, at) => `${account.token} ${config.servers[at]}`).sort();
  for (const refuses of [[], ["accounts"], ["servers"], ["accounts", "servers"]]) {
    const plugin = storedPlugin(values, refuses);
    const error = await applyRosterConfig(plugin.clients, theirs, false).catch((reason) => reason);
    for (const config of [...plugin.seen, plugin.stored.values]) assert.deepEqual(pairs(config), ["TH b.example", "TW a.example"], JSON.stringify(refuses));
    assert.equal(plugin.stored.values.city, "Rome");
    assert.equal(refuses.length === 0 ? plugin.seen.length === 1 : error.fields.join() === "servers,accounts", true, JSON.stringify(refuses));
  }
});

test("addresses the user agreed to change are written together or not at all", async () => {
  const values = { host: "a.example", port: 1, city: "Paris", token: "x" };
  const plugin = storedPlugin(values, ["port"]);
  const error = await applyRosterConfig(plugin.clients, weather({ host: "b.example", port: 2, city: "Rome" }), false, true).catch((reason) => reason);
  assert.deepEqual(plugin.stored.values, { ...values, city: "Rome" });
  assert.deepEqual(error.fields, ["host", "port"]);
});
