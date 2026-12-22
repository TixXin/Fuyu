import assert from "node:assert/strict";
import test from "node:test";
import { firstLine, marketActionCandidate, pluginRowStatus } from "../../../src/desktop/ui/windows/settings/pluginRowStatus.ts";

const live = { live: true, runtime: "ready", builtins: [{ id: "todos", enabled: false }, { id: "music", enabled: true }] };
const plugin = (more = {}) => ({ id: "lin-dev/pomo-stats", name: "Pomo", state: "running", kind: "third-party", source: "market", ...more });
const candidate = (version, more = {}) => ({ version, sha256: "a", size: 1, publishedAt: "2026-11-18", confirmation: { unreviewed: false, network: [], nodeApis: [], provides: [], replaces: [], slots: [] }, ...more });
const market = (more = {}) => ({
  name: "lin-dev/pomo-stats", official: false, publisher: { github: "lin-dev", official: false },
  displayName: { "zh-CN": "专注统计", en: "Focus stats" }, description: { "zh-CN": "", en: "" }, categories: [],
  installedVersion: "0.4.2", enabled: true, source: "market", revoked: false, install: null, manual: null, autoUpdate: null, ...more,
});

test("a running plugin with nothing new is green and asks nothing", () => {
  assert.deepEqual(pluginRowStatus(plugin(), market(), live), { dot: "ok", label: null, note: null, attention: false });
});

test("a plugin that failed to start shows the first line of its last error and needs the user", () => {
  const status = pluginRowStatus(plugin({ state: "failed", lastError: { at: 1, text: "\nTypeError: x is undefined\n    at summarize (stats.mjs:42:18)" } }), market(), live);
  assert.equal(status.dot, "bad");
  assert.equal(status.label, "failed");
  assert.deepEqual(status.note, { kind: "failed", text: "TypeError: x is undefined" });
  assert.ok(status.attention);
});

test("a startup failure card prefers the xxxError line over Node's leading file:line snippet", () => {
  const linkStack = [
    "file:///C:/Users/demo/AppData/Roaming/com.tixxin.fuyu/plugins-v3/packages/@fuyu/countdown/dist/host.js?fuyu-v=1:111",
    'import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "@fuyu/plugin-base/services";',
    "                                     ^^^^^^^^^^^^",
    "SyntaxError: The requested module '@fuyu/plugin-base/services' does not provide an export named 'biometricsV1'",
    "    at ModuleJobSync.instantiateSync (node:internal/modules/esm/module_job:635:19)",
  ].join("\n");
  const status = pluginRowStatus(plugin({ state: "failed", lastError: { at: 1, text: linkStack } }), market(), live);
  assert.deepEqual(status.note, {
    kind: "failed",
    text: "SyntaxError: The requested module '@fuyu/plugin-base/services' does not provide an export named 'biometricsV1'",
  });
  assert.equal(
    firstLine("file:///plugin/dist/host.js:1\nError [ERR_MODULE_NOT_FOUND]: Cannot find package 'missing'\n    at load"),
    "Error [ERR_MODULE_NOT_FOUND]: Cannot find package 'missing'",
  );
  assert.equal(firstLine("plain failure\nsecond line"), "plain failure");
  assert.equal(firstLine("the plugin host exited (exit code: 1) before it was ready\nError: Access denied"), "the plugin host exited (exit code: 1) before it was ready");
});

test("a development plugin whose package.json is rejected says which fields are wrong", () => {
  const reason = "its package.json does not pass the check: license is required (an SPDX id such as MIT); engines.fuyu is required";
  const status = pluginRowStatus(plugin({ state: "failed", source: "dev", reason, blocked: { by: "manifest", errors: [{ path: "license", code: "required", message: "license is required" }] } }), market(), live);
  assert.equal(status.label, "failed");
  assert.deepEqual(status.note, { kind: "failed", text: reason });
});

test("a plugin that waits to be needed is fine and asks nothing, it just says it is not loaded yet", () => {
  const status = pluginRowStatus(plugin({ state: "dormant", blocked: { by: "activation", conditions: ["service:pomo/v1"] } }), market(), live);
  assert.deepEqual(status, { dot: "ok", label: "dormant", note: null, attention: false });
});

test("a restricted plugin whose interface is held back says so while it runs, but never instead of a failure", () => {
  const held = { source: "manual", tier: "restricted", heldClients: ["island"] };
  assert.deepEqual(pluginRowStatus(plugin(held), undefined, live), { dot: "ok", label: null, note: { kind: "interfaceHeld" }, attention: false });
  assert.deepEqual(pluginRowStatus(plugin({ ...held, state: "dormant" }), undefined, live).note, { kind: "interfaceHeld" });
  assert.equal(pluginRowStatus(plugin({ ...held, state: "disabled" }), undefined, live).note, null);
  assert.equal(pluginRowStatus(plugin({ ...held, state: "failed", error: "Error: no" }), undefined, live).note.kind, "failed");
  const updatable = pluginRowStatus(plugin(held), market({ autoUpdate: candidate("0.5.0") }), live);
  assert.deepEqual([updatable.note.kind, updatable.extra?.kind], ["interfaceHeld", "update"]);
  assert.equal(pluginRowStatus(plugin({ source: "manual", tier: "restricted" }), undefined, live).note, null);
});

test("a plugin paused after repeated errors says how many and over how long", () => {
  const status = pluginRowStatus(plugin({ state: "auto-disabled", blocked: { by: "errors", errors: 5, windowMs: 60000 } }), undefined, live);
  assert.deepEqual([status.dot, status.label, status.note], ["bad", "paused", { kind: "paused", errors: 5, seconds: 60 }]);
  assert.ok(status.attention);
});

test("a plugin waiting for a switched-off built-in feature names that feature", () => {
  const status = pluginRowStatus(plugin({ state: "waiting", waitingFor: ["todos/v1"] }), undefined, live);
  assert.deepEqual(status.note, { kind: "waiting", service: "todos/v1", provider: "todos", providerState: "off" });
  assert.equal(status.dot, "wait");
  assert.ok(status.attention);
  const unknown = pluginRowStatus(plugin({ state: "waiting", waitingFor: ["weather/v1"] }), undefined, live);
  assert.deepEqual(unknown.note, { kind: "waiting", service: "weather/v1", provider: null, providerState: "starting" });
});

test("a plugin waiting for a built-in feature that stopped says it stopped, not that it is getting ready (issue #1423)", () => {
  const waiting = plugin({ state: "waiting", waitingFor: ["todos/v1"] });
  const on = { ...live, builtins: [{ id: "todos", enabled: true }] };
  const provider = (state) => ({ id: "todos", name: "todos", state, kind: "builtin", source: "builtin" });
  for (const state of ["failed", "auto-disabled", "safe-mode", "stopped"]) {
    assert.equal(pluginRowStatus(waiting, undefined, { ...on, hosted: [provider(state)] }).note.providerState, "down", state);
  }
  assert.equal(pluginRowStatus(waiting, undefined, { ...on, hosted: [provider("disabled")] }).note.providerState, "off", "the host has it switched off even when the switch list did not load");
  assert.equal(pluginRowStatus(waiting, undefined, { ...on, builtins: null, hosted: [provider("disabled")] }).note.providerState, "off");
  assert.equal(pluginRowStatus(waiting, undefined, { ...on, hosted: [provider("loading")] }).note.providerState, "starting");
  assert.equal(pluginRowStatus(waiting, undefined, on).note.providerState, "starting");
});

test("a switched-off plugin is grey and not something to fix, unless the market revoked it", () => {
  assert.deepEqual(pluginRowStatus(plugin({ state: "disabled" }), market(), live), { dot: "off", label: "off", note: null, attention: false });
  const revoked = pluginRowStatus(plugin({ state: "disabled" }), market({ revoked: true }), live);
  assert.deepEqual(revoked.note, { kind: "revoked", reasons: [] });
  assert.ok(revoked.attention);
});

const reason = { "zh-CN": "会上传剪贴板内容", en: "Uploads clipboard contents" };

test("a version revoked to off carries the market's reasons, from the catalog or from the installed list", () => {
  const fromCatalog = pluginRowStatus(plugin({ state: "disabled" }), market({ revoked: true, revocation: { level: "disable", reasons: [reason] } }), live);
  assert.deepEqual(fromCatalog.note, { kind: "revoked", reasons: [reason] });
  const fromInstalled = pluginRowStatus(plugin({ state: "disabled" }), undefined, live, { level: "disable", reasons: [reason] });
  assert.deepEqual(fromInstalled.note, { kind: "revoked", reasons: [reason] });
  assert.ok(fromInstalled.attention);
});

test("a warn-level revocation shows its reasons on a running plugin and offers a newer version when there is one", () => {
  const revocation = { level: "warn", reasons: [reason] };
  const status = pluginRowStatus(plugin(), market({ revocation }), live);
  assert.deepEqual([status.dot, status.note], ["ok", { kind: "warned", reasons: [reason], update: null }]);
  assert.ok(status.attention);
  const withFix = pluginRowStatus(plugin(), market({ revocation, manual: candidate("0.4.3") }), live);
  assert.deepEqual(withFix.note, { kind: "warned", reasons: [reason], update: "0.4.3" });
});

test("an update held back because the new version does more names what it adds instead of a plain update", () => {
  const added = { nodeApis: ["node:child_process"], network: ["api.example.com"], replaces: [] };
  const status = pluginRowStatus(plugin(), market({ manual: candidate("0.5.0"), autoUpdateHeld: { version: "0.5.0", reason: "new-capabilities", newCapabilities: added } }), live);
  assert.deepEqual(status.note, { kind: "held", version: "0.5.0", added });
  assert.ok(status.attention);
  const trust = pluginRowStatus(plugin(), market({ manual: candidate("0.5.0", { trustChange: "unendorsed-key" }), autoUpdateHeld: { version: "0.5.0", reason: "new-capabilities", newCapabilities: added } }), live);
  assert.equal(trust.note.kind, "trust");
});

test("while the plugin process is unreachable the last state is not trusted", () => {
  const status = pluginRowStatus(plugin({ state: "failed", error: "boom" }), market(), { ...live, live: false });
  assert.deepEqual([status.dot, status.label, status.attention], ["off", "unknown", false]);
});

test("plugins that are not running yet wait for the runtime download", () => {
  assert.equal(pluginRowStatus(plugin({ state: "loading" }), undefined, { ...live, runtime: "downloading" }).label, "waitingRuntime");
  assert.equal(pluginRowStatus(plugin({ state: "loading" }), undefined, live).label, "starting");
});

test("a newer market version is an update note; a changed signing key needs the user", () => {
  const update = pluginRowStatus(plugin(), market({ autoUpdate: candidate("0.5.0", { fresh: true }) }), live);
  assert.deepEqual(update.note, { kind: "update", version: "0.5.0", fresh: true });
  assert.equal(update.attention, false);
  const trust = pluginRowStatus(plugin(), market({ manual: candidate("0.5.0", { confirmation: { ...candidate("0").confirmation, trustChange: "unendorsed-key" } }) }), live);
  assert.deepEqual(trust.note, { kind: "trust", version: "0.5.0" });
  assert.ok(trust.attention);
  assert.equal(pluginRowStatus(plugin(), market({ manual: candidate("0.4.2") }), live).note, null);
});

test("a host problem wins over a market note on the same row", () => {
  const status = pluginRowStatus(plugin({ state: "failed", error: "Error: broken" }), market({ autoUpdate: candidate("0.5.0") }), live);
  assert.equal(status.note.kind, "failed");
});

test("the market offers install before install and update after", () => {
  assert.deepEqual(marketActionCandidate(market({ installedVersion: null, install: candidate("1.0.0") })), { candidate: candidate("1.0.0"), isUpdate: false });
  assert.equal(marketActionCandidate(market()), null);
  assert.equal(firstLine("  \n  only line \n"), "only line");
});

test("a running plugin whose window files Fuyu cannot read names those windows and needs the user", () => {
  const status = pluginRowStatus(plugin({ unreachableClients: ["island", "settings"] }), market(), live);
  assert.deepEqual([status.dot, status.label, status.note], ["bad", null, { kind: "unreachable", windows: ["island", "settings"] }]);
  assert.ok(status.attention);
  assert.equal(pluginRowStatus(plugin({ state: "disabled", unreachableClients: ["island"] }), undefined, live).note, null);
});

test("a plugin held for a missing required plugin says which one and which versions", () => {
  const missing = [{ id: "@ann/give", range: "^1.2.0", found: "1.0.0", off: false }];
  const status = pluginRowStatus(plugin({ state: "waiting", reason: "needs @ann/give ^1.2.0 (1.0.0 is installed)", blocked: { by: "requires", missing } }), market(), live);
  assert.equal(status.label, "waiting");
  assert.deepEqual(status.note, { kind: "requires", missing });
  assert.ok(status.attention);
  const named = pluginRowStatus(plugin({ state: "waiting", blocked: { by: "requires", missing } }), market(), { ...live, nameRequired: () => ({ title: "Give", listed: true }) });
  assert.deepEqual(named.note.missing, [{ ...missing[0], title: "Give", listed: true }]);
});
