import assert from "node:assert/strict";
import test from "node:test";
import { pluginTrustOf } from "../../../src/desktop/ui/windows/settings/pluginEntries.ts";
import { grantNeeds, grantRequests, grantableHere, missingGrantCounts, NO_GRANTS } from "../../../src/desktop/ui/windows/settings/pluginGrantNeeds.ts";
import { pluginRowStatus, rowNotes } from "../../../src/desktop/ui/windows/settings/pluginRowStatus.ts";

const DECLARED = ["system:audio", "computer:control", "windows:read", "biometrics:authenticate", "pointer:global", "selection:read", "approvals:decide", "network:fetch"];

test("every declared permission that still needs the user is listed, and nothing the plugin did not declare", () => {
  assert.deepEqual(grantNeeds(DECLARED), [
    { kind: "system", scope: "audio" },
    { kind: "system", scope: "computer" },
    { kind: "system", scope: "windows-read" },
    { kind: "system", scope: "biometrics" },
    { kind: "pointer", scope: "global" },
    { kind: "selection" },
    { kind: "approvals" },
  ]);
  assert.deepEqual(grantNeeds(["network:fetch", "system:read"]), []);
  assert.deepEqual(grantNeeds(undefined), []);
});

test("permissions already granted drop out, so allowing everything leaves nothing to ask", () => {
  const grants = { system: ["audio", "computer", "windows-read", "biometrics"], pointer: ["global"], selection: true, approvals: true };
  assert.deepEqual(grantNeeds(DECLARED, grants), []);
  assert.deepEqual(grantNeeds(DECLARED, { ...grants, pointer: ["region"] }), [{ kind: "pointer", scope: "global" }]);
});

test("agent approvals need a level picked in the plugin's details, so the prompt does not grant them itself", () => {
  assert.equal(grantableHere({ kind: "approvals" }), false);
  assert.ok(grantNeeds(DECLARED).filter((need) => need.kind !== "approvals").every(grantableHere));
});

test("missing grants are counted per plugin once the grants are known", () => {
  const plugins = [
    { id: "a", permissions: DECLARED },
    { id: "b", permissions: ["network:fetch"] },
    { id: "c", permissions: DECLARED, tier: "restricted" },
  ];
  assert.equal(missingGrantCounts(plugins, null), null);
  assert.deepEqual([...missingGrantCounts(plugins, () => NO_GRANTS)], [["a", 7], ["b", 0], ["c", 0]]);
  assert.deepEqual(grantNeeds(DECLARED, NO_GRANTS, "restricted"), []);
});

test("reading AI conversations needs the user, except for the phone remote, which Fuyu lets through on its own", () => {
  assert.deepEqual(grantNeeds(["agents:transcript"], NO_GRANTS, null, "@ann/notes"), [{ kind: "system", scope: "agents-transcript" }]);
  assert.deepEqual(grantNeeds(["agents:transcript"], { ...NO_GRANTS, system: ["agents-transcript"] }, null, "@ann/notes"), []);
  assert.deepEqual(grantNeeds(["agents:transcript", "computer:control"], NO_GRANTS, null, "@fuyu/mobile-bridge"), [{ kind: "system", scope: "computer" }]);
});

const live = { live: true, runtime: "ready", builtins: [] };
const plugin = (more = {}) => ({ id: "lin-dev/volume", name: "Volume", state: "running", kind: "third-party", source: "market", ...more });

test("a plugin that failed because a permission was never granted asks for the grant instead of showing the raw error", () => {
  const failed = plugin({ state: "failed", lastError: { at: 1, text: "User has not granted this system control permission in plugin details." } });
  const status = pluginRowStatus(failed, undefined, { ...live, missingGrants: new Map([["lin-dev/volume", 2]]) });
  assert.deepEqual([status.dot, status.label, status.note, status.attention], ["bad", "failed", { kind: "grant", count: 2 }, true]);
});

test("a running plugin with ungranted permissions still points at them, a turned-off one does not", () => {
  const context = { ...live, missingGrants: new Map([["lin-dev/volume", 1]]) };
  assert.deepEqual(pluginRowStatus(plugin(), undefined, context).note, { kind: "grant", count: 1 });
  assert.equal(pluginRowStatus(plugin({ state: "disabled" }), undefined, context).note, null);
  assert.equal(pluginRowStatus(plugin(), undefined, { ...live, missingGrants: new Map([["lin-dev/volume", 0]]) }).note, null);
});

test("only running plugins with something that can be allowed on the spot are offered together", () => {
  const entry = (id, permissions, more = {}) => ({ id, title: id, enabled: true, plugin: { permissions, ...more.plugin }, status: { label: null, ...more.status }, ...(more.enabled === false ? { enabled: false } : {}) });
  const entries = [
    entry("a", ["system:audio", "approvals:decide"]),
    entry("broken", ["system:power"], { status: { label: "failed" } }),
    entry("off", ["system:audio"], { enabled: false }),
    entry("restricted", ["system:audio"], { plugin: { tier: "restricted" } }),
    entry("approvals", ["approvals:decide"]),
    entry("done", ["system:audio"]),
  ];
  const grantsOf = (id) => (id === "done" ? { ...NO_GRANTS, system: ["audio"] } : NO_GRANTS);
  assert.deepEqual(grantRequests(entries, null), []);
  assert.deepEqual(grantRequests(entries, grantsOf).map((item) => [item.id, item.needs.length, item.restart]), [["a", 2, false], ["broken", 1, true]]);
});

test("a market warning stays next to the request to allow abilities, and a withdrawn plugin is never asked for", () => {
  const context = { ...live, missingGrants: new Map([["lin-dev/volume", 2]]) };
  const reasons = [{ "zh-CN": "会上传剪贴板内容", en: "Uploads clipboard contents" }];
  const warned = pluginRowStatus(plugin(), undefined, context, { level: "warn", reasons });
  assert.deepEqual(rowNotes(warned).map((note) => note.kind), ["warned", "grant"]);
  const revoked = pluginRowStatus(plugin(), undefined, context, { level: "disable", reasons });
  assert.deepEqual(rowNotes(revoked).map((note) => note.kind), ["revoked"]);
  const entry = (id, level) => ({ id, title: id, enabled: true, plugin: { permissions: ["system:audio"] }, status: { label: null }, revocation: { level, reasons } });
  assert.deepEqual(grantRequests([entry("warned", "warn"), entry("gone", "disable")], () => NO_GRANTS).map((item) => [item.id, item.warning]), [["warned", reasons]]);
});

test("trust is offered for unreviewed plugins only, and a switched-off one is not called trusted", () => {
  const entry = (source, more = {}) => ({ source, enabled: true, plugin: {}, ...more });
  assert.equal(pluginTrustOf(entry("market", { plugin: { tier: "restricted" }, unreviewed: true })), "restricted");
  assert.equal(pluginTrustOf(entry("market", { unreviewed: true })), "trusted");
  assert.equal(pluginTrustOf(entry("market")), null);
  assert.equal(pluginTrustOf(entry("official")), null);
  assert.equal(pluginTrustOf(entry("manual")), "trusted");
  assert.equal(pluginTrustOf(entry("manual", { signature: { status: "verified-market" } })), null);
  assert.equal(pluginTrustOf(entry("manual", { enabled: false })), null);
});
