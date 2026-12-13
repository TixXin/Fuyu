import assert from "node:assert/strict";
import { test } from "node:test";
import { buildServiceTakeoverRows, planTakeoverSwitch } from "../../../src/desktop/ui/windows/settings/pluginServiceTakeover.ts";

const builtinAi = (more = {}) => ({
  id: "ai-services",
  name: "ai-services",
  kind: "builtin",
  source: "builtin",
  state: "running",
  provides: ["translator/v1", "ai/v1"],
  ...more,
});

const thirdParty = (id, title, more = {}) => ({
  id,
  title,
  managed: more.source !== "dev",
  plugin: {
    id,
    name: title,
    kind: "third-party",
    source: "market",
    state: "running",
    replaces: ["translator/v1"],
    ...more,
  },
});

test("buildServiceTakeoverRows returns empty when no plugin declares replaces", () => {
  const rows = buildServiceTakeoverRows({
    plugins: [builtinAi()],
    services: [{ name: "translator/v1", plugin: "ai-services", methods: ["translate"], events: [] }],
    entries: [],
    builtins: [{ id: "ai-services", enabled: true }],
  });
  assert.deepEqual(rows, []);
});

test("single replacement active and restore to built-in plan", () => {
  const deepl = thirdParty("@acme/deepl", "DeepL");
  const rows = buildServiceTakeoverRows({
    plugins: [builtinAi({ replacedServices: [{ service: "translator/v1", by: "@acme/deepl" }] }), deepl.plugin],
    services: [{ name: "translator/v1", plugin: "@acme/deepl", methods: ["translate"], events: [] }],
    entries: [deepl],
    builtins: [{ id: "ai-services", enabled: true }],
  });

  assert.equal(rows.length, 1);
  assert.equal(rows[0].service, "translator/v1");
  assert.equal(rows[0].builtinId, "ai-services");
  assert.equal(rows[0].activeKind, "plugin");
  assert.equal(rows[0].activeProviderId, "@acme/deepl");
  assert.equal(rows[0].hasConflict, false);
  assert.equal(rows[0].candidates[0].active, true);

  assert.deepEqual(planTakeoverSwitch(rows[0], "builtin"), {
    disable: ["@acme/deepl"],
    enable: null,
    restart: false,
    enableBuiltin: null,
  });

  const rowsBuiltinOff = buildServiceTakeoverRows({
    plugins: [builtinAi({ state: "disabled" }), deepl.plugin],
    services: [{ name: "translator/v1", plugin: "@acme/deepl", methods: ["translate"], events: [] }],
    entries: [deepl],
    builtins: [{ id: "ai-services", enabled: false }],
  });
  assert.deepEqual(planTakeoverSwitch(rowsBuiltinOff[0], "builtin"), {
    disable: ["@acme/deepl"],
    enable: null,
    restart: false,
    enableBuiltin: "ai-services",
  });
});

test("multi-candidate conflict detection, switching between candidates, and restoring built-in", () => {
  const deepl = thirdParty("@acme/deepl", "DeepL", { state: "running" });
  const google = thirdParty("@bob/google-tx", "Google Translate", { state: "failed" });
  const bing = thirdParty("@carol/bing-tx", "Bing", { state: "disabled" });

  const rows = buildServiceTakeoverRows({
    plugins: [builtinAi({ replacedServices: [{ service: "translator/v1", by: "@acme/deepl" }] }), deepl.plugin, google.plugin, bing.plugin],
    services: [{ name: "translator/v1", plugin: "@acme/deepl", methods: ["translate"], events: [] }],
    entries: [deepl, google, bing],
    builtins: [{ id: "ai-services", enabled: true }],
  });

  assert.equal(rows.length, 1);
  assert.equal(rows[0].hasConflict, true);
  assert.deepEqual(rows[0].candidates.map((c) => c.id), ["@acme/deepl", "@bob/google-tx", "@carol/bing-tx"]);

  assert.deepEqual(planTakeoverSwitch(rows[0], "@bob/google-tx"), {
    disable: ["@acme/deepl"],
    enable: "@bob/google-tx",
    restart: true,
    enableBuiltin: null,
  });

  assert.deepEqual(planTakeoverSwitch(rows[0], "@carol/bing-tx"), {
    disable: ["@acme/deepl", "@bob/google-tx"],
    enable: "@carol/bing-tx",
    restart: false,
    enableBuiltin: null,
  });

  assert.deepEqual(planTakeoverSwitch(rows[0], "builtin"), {
    disable: ["@acme/deepl", "@bob/google-tx"],
    enable: null,
    restart: false,
    enableBuiltin: null,
  });
});

test("restricted candidates cannot be selected to take over a service", () => {
  const hand = thirdParty("@hand/tx", "Hand Translate", { source: "manual", tier: "restricted", state: "running" });
  const rows = buildServiceTakeoverRows({
    plugins: [builtinAi(), hand.plugin],
    services: [{ name: "translator/v1", plugin: "ai-services", methods: ["translate"], events: [] }],
    entries: [hand],
    builtins: [{ id: "ai-services", enabled: true }],
  });

  assert.equal(rows.length, 1);
  assert.equal(rows[0].activeKind, "builtin");
  assert.equal(rows[0].hasConflict, false);
  assert.equal(rows[0].candidates[0].restricted, true);
  assert.deepEqual(planTakeoverSwitch(rows[0], "@hand/tx"), {
    disable: [],
    enable: null,
    restart: false,
    enableBuiltin: null,
  });
});
