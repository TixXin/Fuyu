import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { test } from "node:test";
import { findDevMenuMarkers } from "../../../scripts/mobile/release-lib.mjs";

const { stripDevBonjour } = createRequire(import.meta.url)("../../../src/mobile/plugins/withStoreBonjour.cjs");

const pluginNames = async (store) => {
  const previous = process.env.FUYU_STORE_BUILD;
  process.env.FUYU_STORE_BUILD = store;
  try {
    const { default: config } = await import(`../../../src/mobile/app.config.ts?store=${store}`);
    return config.plugins.map((entry) => (Array.isArray(entry) ? entry[0] : entry));
  } finally {
    if (previous === undefined) delete process.env.FUYU_STORE_BUILD;
    else process.env.FUYU_STORE_BUILD = previous;
  }
};

test("a store build's Info.plist passes the dev menu scan", () => {
  const plist = stripDevBonjour({ NSBonjourServices: ["_fuyu-remote._tcp", "_expo._tcp"] });

  assert.deepEqual(plist.NSBonjourServices, ["_fuyu-remote._tcp"]);
  assert.deepEqual(findDevMenuMarkers(JSON.stringify(plist)), []);
});

test("only store builds strip the service, after the dev client has added it", async () => {
  const store = await pluginNames("1");
  const development = await pluginNames("0");
  const strip = "./plugins/withStoreBonjour.cjs";

  assert.ok(store.indexOf(strip) >= 0 && store.indexOf(strip) < store.indexOf("expo-dev-client"));
  assert.equal(development.includes(strip), false);
});
