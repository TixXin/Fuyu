import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_AGENT_PUSH_SETTINGS, normalizeAgentPushSettings } from "../../../src/desktop/ui/features/agent-status/push/storage.ts";

test("phone push is off by default and pushes only after 5 minutes away", () => {
  assert.deepEqual(normalizeAgentPushSettings(null), DEFAULT_AGENT_PUSH_SETTINGS);
  assert.equal(DEFAULT_AGENT_PUSH_SETTINGS.enabled, false);
  assert.equal(DEFAULT_AGENT_PUSH_SETTINGS.awayMinutes, 5);
});

test("saved push settings are read safely", () => {
  const read = normalizeAgentPushSettings({ enabled: true, server: "  http://nas:8080 ", events: { completed: false, extra: true }, awayMinutes: 7 });
  assert.deepEqual(read, {
    enabled: true,
    server: "http://nas:8080",
    events: { waiting: true, completed: false, failed: true, quotaLow: false, quotaReset: true, officialReset: true },
    awayMinutes: 5,
    channel: "bark",
    mutedHosts: [],
    ccConnect: {},
    titleOnly: false,
  });
  assert.equal(normalizeAgentPushSettings({ awayMinutes: 0 }).awayMinutes, 0);
  assert.equal(normalizeAgentPushSettings({ server: 42 }).server, "");
});

test("the old single cc-connect project becomes this computer's, keeping only chat keys, once each", () => {
  const read = normalizeAgentPushSettings({ channel: "ccConnect", ccConnect: { project: " pc ", chats: ["telegram:1:1", "telegram:1:1", "nope", 7] } });
  assert.equal(read.channel, "ccConnect");
  assert.deepEqual(read.ccConnect, { "": { chats: [{ project: "pc", key: "telegram:1:1", agent: "claudecode" }], viaLocal: false } });
  assert.equal(normalizeAgentPushSettings({ channel: "sms" }).channel, "bark");
});

test("each computer keeps its chats of any number of projects", () => {
  const read = normalizeAgentPushSettings({
    mutedHosts: ["zcm6", "zcm6", 3],
    ccConnect: {
      "": { chats: [{ project: "pc", key: "telegram:1:1", agent: "claudecode" }, { project: "cx", key: "telegram:1:1", agent: "codex" }] },
      zcm6: { chats: [{ project: "zcm6", key: "discord:2:3" }, { project: "", key: "x:1" }], viaLocal: true },
    },
  });
  assert.deepEqual(read.mutedHosts, ["zcm6"]);
  assert.equal(read.ccConnect[""].chats.length, 2);
  assert.deepEqual(read.ccConnect.zcm6, { chats: [{ project: "zcm6", key: "discord:2:3", agent: null }], viaLocal: true });
});

test("pushing only titles to chats is off until it is switched on", () => {
  assert.equal(normalizeAgentPushSettings({}).titleOnly, false);
  assert.equal(normalizeAgentPushSettings({ titleOnly: true }).titleOnly, true);
});
