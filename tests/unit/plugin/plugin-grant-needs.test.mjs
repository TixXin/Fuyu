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

test("reading AI conversations or clipboard history needs the user, except for the phone remote, which Fuyu lets through on its own", () => {
  assert.deepEqual(grantNeeds(["agents:transcript"], NO_GRANTS, null, "@ann/notes"), [{ kind: "system", scope: "agents-transcript" }]);
  assert.deepEqual(grantNeeds(["agents:transcript"], { ...NO_GRANTS, system: ["agents-transcript"] }, null, "@ann/notes"), []);
  assert.deepEqual(grantNeeds(["agents:transcript", "computer:control"], NO_GRANTS, null, "@fuyu/mobile-bridge"), [{ kind: "system", scope: "computer" }]);
  assert.deepEqual(grantNeeds(["clipboard:read"], NO_GRANTS, null, "@ann/notes"), [{ kind: "system", scope: "clipboard-read" }]);
  assert.deepEqual(grantNeeds(["clipboard:read"], { ...NO_GRANTS, system: ["clipboard-read"] }, null, "@ann/notes"), []);
  assert.deepEqual(grantNeeds(["clipboard:read"], NO_GRANTS, "restricted", "@ann/notes"), []);
  assert.deepEqual(grantNeeds(["clipboard:read"], NO_GRANTS, null, "@fuyu/mobile-bridge"), []);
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

const BRIDGE = ["approvals:read", "approvals:decide", "system:read", "system:power", "system:audio", "system:display", "computer:read", "computer:control", "agents:transcript"];
const BRIDGE_ID = "@fuyu/mobile-bridge";

test("the phone remote offers every ability it needs in the one prompt, approvals at the highest level", () => {
  for (const source of ["market", "dev", "builtin"]) {
    const needs = grantNeeds(BRIDGE, NO_GRANTS, null, BRIDGE_ID, source);
    assert.deepEqual(needs, [
      { kind: "system", scope: "audio" },
      { kind: "system", scope: "display" },
      { kind: "system", scope: "power" },
      { kind: "system", scope: "computer" },
      { kind: "approvals", level: "allow-session-and-deny" },
    ]);
    assert.ok(needs.every(grantableHere));
  }
});

test("only the phone remote from a trusted source gets approvals into the prompt, any other plugin keeps them in the details", () => {
  for (const [id, source] of [[BRIDGE_ID, "manual"], [BRIDGE_ID, "file"], [BRIDGE_ID, undefined], ["@ann/phone", "market"], ["@fuyu/mobile-bridge-fake", "market"]]) {
    const approvals = grantNeeds(BRIDGE, NO_GRANTS, null, id, source).find((need) => need.kind === "approvals");
    assert.deepEqual(approvals, { kind: "approvals" });
    assert.equal(grantableHere(approvals), false);
  }
});

test("what the phone remote already has is not asked again, so an upgraded level is never offered", () => {
  const have = { ...NO_GRANTS, approvals: true, system: ["audio"] };
  assert.deepEqual(grantNeeds(BRIDGE, have, null, BRIDGE_ID, "market").map((need) => need.kind === "system" ? need.scope : need.kind), ["display", "power", "computer"]);
});

test("the all-at-once dialog never carries the phone remote's approvals, they are only chosen in its own prompt", () => {
  const entry = { id: BRIDGE_ID, title: "Phone", enabled: true, plugin: { permissions: BRIDGE, source: "market" }, status: { label: null } };
  const [request] = grantRequests([entry], () => NO_GRANTS);
  assert.ok(request.needs.length === 4 && request.needs.every((need) => need.kind === "system"));
  assert.deepEqual(grantRequests([{ ...entry, plugin: { permissions: ["approvals:decide"], source: "market" } }], () => NO_GRANTS), []);
});

test("when the existing approval levels could not be read, the approvals item is left out so a lower level is never raised by mistake", () => {
  const unknown = { ...NO_GRANTS, approvalsUnknown: true };
  assert.deepEqual(grantNeeds(BRIDGE, unknown, null, BRIDGE_ID, "market").map((need) => need.kind), ["system", "system", "system", "system"]);
  assert.deepEqual(grantNeeds(["approvals:decide"], unknown, null, BRIDGE_ID, "market"), []);
});
