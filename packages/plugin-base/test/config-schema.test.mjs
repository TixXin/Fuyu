import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { checkPropertyValue, defaultsOf, secretKeysOf } from "../src/host/config-schema.mjs";
import { PluginConfig } from "../src/host/plugin-config.mjs";
import { SOURCE } from "../src/host/sources.mjs";

const SCHEMA = {
  type: "object",
  properties: {
    city: { type: "string", default: "Beijing" },
    units: { type: "array", items: { type: "string", enum: ["c", "f"] }, maxItems: 2, default: ["c"] },
    feeds: { type: "array", items: { type: "object", properties: { url: { type: "string" }, every: { type: "integer", minimum: 1 } } } },
    proxy: { type: "object", properties: { host: { type: "string" }, port: { type: "integer", maximum: 65535 } } },
    token: { type: "string", format: "secret", default: "leaked" },
    folder: { type: "string", format: "folder" },
  },
};
const props = SCHEMA.properties;

test("lists, objects and their items are checked against the schema", () => {
  assert.equal(checkPropertyValue("units", ["c", "f"], props.units), null);
  assert.match(checkPropertyValue("units", ["k"], props.units), /units\[0\]" must be one of "c", "f"/);
  assert.match(checkPropertyValue("units", ["c", "f", "c"], props.units), /at most 2 items/);
  assert.match(checkPropertyValue("units", "c", props.units), /must be a list/);
  assert.equal(checkPropertyValue("feeds", [{ url: "https://a", every: 5 }], props.feeds), null);
  assert.match(checkPropertyValue("feeds", [{ url: "https://a", every: 0 }], props.feeds), /feeds\[0\]\.every" must be >= 1/);
  assert.match(checkPropertyValue("feeds", [{ link: "x" }], props.feeds), /unknown config key "feeds\[0\]\.link"/);
  assert.equal(checkPropertyValue("proxy", { host: "h", port: 80 }, props.proxy), null);
  assert.match(checkPropertyValue("proxy", { port: 70000 }, props.proxy), /proxy\.port" must be <= 65535/);
  assert.equal(checkPropertyValue("folder", "/tmp", props.folder), null);
});

test("nesting stops at one level, and a secret lives only at the top", () => {
  const deep = { type: "object", properties: { inner: { type: "object", properties: { x: { type: "string" } } } } };
  assert.match(checkPropertyValue("deep", { inner: { x: "1" } }, deep), /nests objects too deeply/);
  const listInList = { type: "array", items: { type: "array", items: { type: "string" } } };
  assert.match(checkPropertyValue("grid", [["a"]], listInList), /cannot hold a list inside a list/);
  const hidden = { type: "object", properties: { key: { type: "string", format: "secret" } } };
  assert.match(checkPropertyValue("auth", { key: "k" }, hidden), /only be a secret at the top level/);
});

test("a secret field never takes a value or a default in config.json", () => {
  assert.match(checkPropertyValue("token", "abc", props.token), /is a secret/);
  assert.deepEqual(secretKeysOf(SCHEMA), ["token"]);
  assert.deepEqual(defaultsOf(SCHEMA), { city: "Beijing", units: ["c"] });
});

function openConfig(secrets) {
  const dataRoot = mkdtempSync(join(tmpdir(), "fuyu-config-schema-"));
  after(() => rmSync(dataRoot, { recursive: true, force: true }));
  const config = new PluginConfig({ dataRoot, services: null, secrets });
  config.ctx = { loader: { entries: () => [{ options: { id: "@ann/demo", name: "@ann/demo", [SOURCE]: { configSchema: SCHEMA } } }] } };
  return { config, dataRoot };
}

function fakeSecrets() {
  const store = new Map();
  const calls = [];
  return {
    calls,
    async ask(method, plugin, params) {
      calls.push([method, plugin, params.name ?? null]);
      if (method === "list") return { names: [...store.keys()] };
      if (method === "set") store.set(params.name, params.value);
      if (method === "remove") store.delete(params.name);
      return null;
    },
  };
}

test("a secret field goes to the credential store under config.<key>, and the entry says whether it is set", async () => {
  const secrets = fakeSecrets();
  const { config, dataRoot } = openConfig(secrets);
  const heard = [];
  config.handle = { emitOwn: (event, payload) => heard.push([event, payload.id]) };

  assert.deepEqual((await config.withSecrets(config.get({ id: "@ann/demo" }))).secrets, { token: false });
  const saved = await config.setSecret({ id: "@ann/demo", key: "token", value: "s3cret" });
  assert.deepEqual(saved.secrets, { token: true });
  assert.equal(Object.hasOwn(saved.values, "token"), false);
  assert.deepEqual(secrets.calls.filter(([method]) => method !== "list"), [["set", "@ann/demo", "config.token"]]);
  assert.deepEqual(heard, [["changed", "@ann/demo"]]);
  assert.throws(() => readFileSync(join(dataRoot, "@ann", "demo", "config.json"), "utf8"), /ENOENT/);

  const cleared = await config.setSecret({ id: "@ann/demo", key: "token", value: "" });
  assert.deepEqual(cleared.secrets, { token: false });
  assert.deepEqual(secrets.calls.at(-2), ["remove", "@ann/demo", "config.token"]);
});

test("only declared secret fields are stored, and set refuses to write one into config.json", async () => {
  const { config } = openConfig(fakeSecrets());
  await assert.rejects(config.setSecret({ id: "@ann/demo", key: "city", value: "x" }), /not a secret field/);
  await assert.rejects(config.setSecret({ id: "@ann/demo", key: "token", value: 5 }), /string value or null/);
  assert.throws(() => config.set({ id: "@ann/demo", values: { token: "plain" } }), /is a secret/);
  const { config: offline } = openConfig(null);
  await assert.rejects(offline.setSecret({ id: "@ann/demo", key: "token", value: "x" }), /credential store is not available/);
});

test("a window learns whether any key is stored for the plugin, and an unreadable list counts as yes", async () => {
  const secrets = fakeSecrets();
  const { config } = openConfig(secrets);
  const entry = () => config.withStoredSecrets(config.get({ id: "@ann/other" }));
  assert.equal((await entry()).hasSecrets, false);
  await secrets.ask("set", "@ann/other", { name: "session", value: "s" });
  assert.equal((await entry()).hasSecrets, true);
  secrets.ask = async () => {
    throw new Error("offline");
  };
  assert.equal((await entry()).hasSecrets, true);
});
