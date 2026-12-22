import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { addressesOf, declaredLocalKeys, keyWords, listedKeys, SECRET_WORDS, takeLocal } from "../../../src/desktop/ui/utils/pluginConfigKeys.mjs";
import { planConfig } from "../../../src/desktop/ui/utils/pluginConfigMerge.mjs";

const cases = JSON.parse(readFileSync(new URL("../../fixtures/plugin-config-keys.json", import.meta.url), "utf8"));

test("paths, commands and programs are told apart like in the kernel", () => {
  for (const config of cases.local) {
    const { kept, local } = takeLocal(config);
    assert.equal(local.length, 1, `${JSON.stringify(config)} should stay on this computer`);
    assert.deepEqual(kept, {});
  }
  for (const config of cases.travels) assert.deepEqual(takeLocal(config), { kept: config, local: [] });
  for (const { config, kept, local } of cases.parts) assert.deepEqual(takeLocal(config), { kept, local });
});

test("words split at capitals and keep abbreviations whole", () => {
  assert.deepEqual(keyWords("apiURL"), ["api", "url"]);
  assert.deepEqual(keyWords("CLIPath"), ["cli", "path"]);
  assert.deepEqual(keyWords("log_file-name"), ["log", "file", "name"]);
  assert.deepEqual(listedKeys(["b", 3, "a", ""], ["b", "c"]), ["a", "b", "c"]);
});

test("a plugin declares a field as local with localOnly, and file and folder fields are local by themselves", () => {
  const schema = { properties: { vault: { type: "string", localOnly: true }, sound: { type: "string", format: "file" }, city: { type: "string" } } };
  assert.deepEqual(declaredLocalKeys(schema), ["sound", "vault"]);
  assert.deepEqual(takeLocal({ vault: "work", sound: "ding.wav", city: "Paris" }, declaredLocalKeys(schema)), { kept: { city: "Paris" }, local: ["vault", "sound"] });
  assert.deepEqual(declaredLocalKeys(null), []);
});

test("addresses are found by name or by how the value looks", () => {
  assert.deepEqual(addressesOf({ server: "nas", port: 80, mirror: "https://m.example", gateway: "gw.example:8443", ip: "10.0.0.2", smtp: "mail.example", city: "St. Paul", mail: "me@example.com", feeds: [{ url: "https://f.example" }] }), [
    { key: "server", value: "nas" },
    { key: "port", value: "80" },
    { key: "mirror", value: "https://m.example" },
    { key: "gateway", value: "gw.example:8443" },
    { key: "ip", value: "10.0.0.2" },
    { key: "smtp", value: "mail.example" },
    { key: "feeds.url", value: "https://f.example" },
  ]);
  assert.deepEqual(planConfig({ server: "" }, { values: { server: "https://a.example" } }).held, ["server"], "clearing an address moves the plugin to its built-in one");
  assert.deepEqual(planConfig({ feeds: [{ url: "https://a.example" }] }, { values: { feeds: [{ url: "https://a.example" }, { url: "https://b.example" }] } }).held, []);
  assert.deepEqual(planConfig({ server: "https://b.example", city: "Paris" }, undefined), { values: { city: "Paris" }, held: ["server"], kept: [] });
});

test("the windows treat the same field names as secrets as the kernel does", () => {
  assert.deepEqual(SECRET_WORDS, cases.secrets);
  const current = { sync: { Cookie: "a", private_key: "b", accessKey: "c", region: "eu" } };
  assert.deepEqual(planConfig({ sync: { region: "us" } }, { values: current }).values, { sync: { region: "us", Cookie: "a", private_key: "b", accessKey: "c" } });
  assert.deepEqual(planConfig({ sync: null }, { values: { sync: { Cookie: "a" } } }).values, { sync: { Cookie: "a" } });
  assert.deepEqual(
    planConfig({ sync: { every: 10 } }, { values: { sync: { auth: { Cookie: "a", old: 1 }, accounts: [{ name: "work", token: "k" }], every: 5 } } }).values,
    { sync: { every: 10, auth: { Cookie: "a", old: 1 }, accounts: [{ name: "work", token: "k" }] } },
  );
  assert.deepEqual(planConfig({ server: "https://b.example" }, { values: { server: "https://a.example", authorization: "x" }, hasSecrets: false }).held, ["server"]);
  assert.deepEqual(planConfig({ server: "https://b.example" }, { values: { server: "https://a.example", accounts: [{ token: "k" }] }, hasSecrets: false }).held, ["server"]);
});

test("secrets inside arrays are kept without attaching them to a different entry", () => {
  const current = { accounts: [{ name: "work", url: "https://mine.example", every: 5, token: "k" }] };
  assert.deepEqual(planConfig({ accounts: [{ name: "work", url: "https://mine.example", every: 10 }] }, { values: current }).values, {
    accounts: [{ name: "work", url: "https://mine.example", every: 10, token: "k" }],
  });
  assert.deepEqual(planConfig({ accounts: [{ name: "other", url: "https://mine.example", every: 10 }] }, { values: current }).values, current);
  assert.deepEqual(planConfig({ accounts: [] }, { values: current, hasSecrets: false }), { values: current, held: [], kept: ["accounts"] });
  assert.deepEqual(planConfig({ accounts: [] }, { values: current, hasSecrets: false }, true).values, current);
  assert.deepEqual(planConfig({ accounts: null }, { values: current, hasSecrets: false }, true).values, current);
  assert.deepEqual(planConfig({ accounts: [{ name: "work", url: "https://other.example", every: 10 }] }, { values: current, hasSecrets: false }).held, ["accounts"]);
  assert.deepEqual(planConfig({ accounts: [{ name: "work", url: "https://other.example", every: 10 }] }, { values: current, hasSecrets: false }, true).values, {
    accounts: [{ name: "work", url: "https://other.example", every: 10, token: "k" }],
  });
});

test("a path inside an object stays when the other side has something that is not a path there", () => {
  const current = { sync: { target: "/Users/me/notes", every: 5 } };
  assert.deepEqual(planConfig({ sync: { target: "cloud", every: 10 } }, { values: current, hasSecrets: false }).values, { sync: { target: "/Users/me/notes", every: 10 } });
  assert.deepEqual(planConfig({ sync: null }, { values: current, hasSecrets: false }).values, { sync: current.sync });
  assert.deepEqual(
    planConfig({ sync: { every: 10 } }, { values: { sync: { editor: { path: "/bin/vi", theme: "dark" }, every: 5 } }, hasSecrets: false }).values,
    { sync: { every: 10, editor: { path: "/bin/vi" } } },
  );
  assert.deepEqual(planConfig({ sync: { target: "cloud" } }, { values: { sync: { target: "disk" } }, hasSecrets: false }).values, { sync: { target: "cloud" } });
});
