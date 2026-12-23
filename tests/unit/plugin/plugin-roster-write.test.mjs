import assert from "node:assert/strict";
import { test } from "node:test";
import { applyRosterConfig, writeFailure } from "../../../src/desktop/ui/windows/settings/pluginRosterModel.ts";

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
    assert.equal(plugin.seen.length, refuses.length === 0 ? 1 : 0, JSON.stringify(refuses));
    if (refuses.length > 0) assert.deepEqual([error.fields, plugin.stored.values], [["servers", "accounts", "city"], values]);
  }
});

test("beside a key, a refused set that carries an address leaves everything as it was", async () => {
  const servers = ["a.example", "b.example"];
  const cases = [
    [{ servers, active: 0, token: "T" }, { servers: servers.toReversed(), active: 1 }, "servers", false],
    [{ servers, names: ["w", "h"], token: "" }, { servers: servers.toReversed(), names: ["h", "w"] }, "names", true],
    [{ tls: true, city: "Paris", token: "T" }, { tls: false, city: "Rome" }, "city", false],
  ];
  for (const [values, config, refused, hasSecrets] of cases) {
    for (const agreed of [false, true]) {
      const plugin = storedPlugin(values, [refused]);
      plugin.stored.hasSecrets = hasSecrets;
      await applyRosterConfig(plugin.clients, weather(config), false, agreed).catch((reason) => reason);
      assert.deepEqual([plugin.seen, plugin.stored.values], [[], values], `${refused} ${agreed}`);
    }
  }
});

test("without an address or without a key, the fields that can be written still are", async () => {
  const beside = storedPlugin({ city: "Paris", unit: "c", token: "T" }, ["unit"]);
  const first = await applyRosterConfig(beside.clients, weather({ city: "Rome", unit: "f" }), false).catch((reason) => reason);
  assert.deepEqual([first.fields, beside.stored.values], [["unit"], { city: "Rome", unit: "c", token: "T" }]);
  assert.equal(writeFailure(first, (reason) => reason.message, " (none)"), "unit: not accepted");
  const open = storedPlugin({ city: "Paris", server: "a.example", unit: "c" }, ["unit"]);
  const second = await applyRosterConfig(open.clients, weather({ city: "Rome", server: "b.example", unit: "f" }), false).catch((reason) => reason);
  assert.deepEqual([second.fields, open.stored.values], [["unit"], { city: "Rome", server: "b.example", unit: "c" }]);
});

test("addresses the user agreed to change are written together or not at all", async () => {
  const values = { host: "a.example", port: 1, city: "Paris", token: "x" };
  const plugin = storedPlugin(values, ["port"]);
  const error = await applyRosterConfig(plugin.clients, weather({ host: "b.example", port: 2, city: "Rome" }), false, true).catch((reason) => reason);
  assert.deepEqual(plugin.stored.values, values);
  assert.deepEqual(error.fields, ["host", "port", "city"]);
  assert.equal(writeFailure(error, (reason) => reason.message, " (none)"), "host, port, city: not accepted (none)");
});
