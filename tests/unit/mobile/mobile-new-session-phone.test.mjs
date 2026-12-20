import assert from "node:assert/strict";
import { test } from "node:test";
import {
  canSubmitNewSession,
  formatRetrySeconds,
  generateNewSessionClientId,
  NEW_SESSION_ENABLED,
  NEW_SESSION_MAX_TEXT_BYTES,
  newSessionErrorTextKey,
  parseNewSessionLog,
  parseNewSessionOptions,
  shouldShowNewSessionEntry,
  submitNewSessionGuarded,
  supportsNewSessionFeature,
} from "../../../src/mobile/src/ui/newSession/newSessionState.ts";
import { newSessionZh } from "../../../src/mobile/src/i18n/newSessionZh.ts";
import { newSessionEn } from "../../../src/mobile/src/i18n/newSessionEn.ts";
import { createHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";

const VALID_OPTIONS = parseNewSessionOptions({
  allowed: true,
  dirs: [{ id: "dir-1", label: "Fuyu", path: "~/projects/Fuyu" }],
  agents: [{ provider: "claudeCode", permissionModes: ["default", "plan"] }],
  limits: { minIntervalMs: 30_000, perTenMinutes: 3, perDay: 20, maxRunning: 2 },
});

test("mobile entry stays hidden while feature flag is off, when old desktop lacks feature, or when options are empty", () => {
  assert.equal(NEW_SESSION_ENABLED, false);
  assert.equal(shouldShowNewSessionEntry(VALID_OPTIONS), false);
  assert.equal(shouldShowNewSessionEntry(VALID_OPTIONS, true), true);
  assert.equal(shouldShowNewSessionEntry(null, true), false);
  assert.equal(parseNewSessionOptions({ allowed: false, dirs: [{ id: "d", label: "d", path: "~/d" }], agents: [{ provider: "claudeCode", permissionModes: ["default"] }] }), null);
  assert.equal(parseNewSessionOptions({ allowed: true, dirs: [], agents: [{ provider: "claudeCode", permissionModes: ["default"] }] }), null);
  assert.equal(supportsNewSessionFeature({ features: ["transcript.before"], methods: ["agents.sessions"] }), false);
  assert.equal(
    supportsNewSessionFeature({
      features: ["agents.newSession"],
      methods: ["agents.newSessionOptions", "agents.newSession"],
    }),
    true,
  );
});

test("new session submit is disabled offline, rejects >32KB, requires biometric auth, and never enqueues offline", async () => {
  assert.equal(canSubmitNewSession({ online: false, submitting: false, dirId: "dir-1", provider: "claudeCode", text: "hi", enabled: true }), false);
  assert.equal(canSubmitNewSession({ online: true, submitting: true, dirId: "dir-1", provider: "claudeCode", text: "hi", enabled: true }), false);
  assert.equal(canSubmitNewSession({ online: true, submitting: false, dirId: "dir-1", provider: "claudeCode", text: "   ", enabled: true }), false);
  assert.equal(canSubmitNewSession({ online: true, submitting: false, dirId: "dir-1", provider: "claudeCode", text: "a".repeat(NEW_SESSION_MAX_TEXT_BYTES + 1), enabled: true }), false);
  assert.equal(canSubmitNewSession({ online: true, submitting: false, dirId: "dir-1", provider: "claudeCode", text: "hello", enabled: true }), true);

  let authCalls = 0;
  let rpcCalls = 0;
  const payload = { dirId: "dir-1", provider: "claudeCode", text: "hello", permissionMode: "default", clientId: generateNewSessionClientId() };

  const offlineRes = await submitNewSessionGuarded({
    enabled: true,
    online: false,
    authenticate: async () => ((authCalls += 1), true),
    promptMessage: "auth",
    cancelLabel: "cancel",
    request: async () => ((rpcCalls += 1), { accepted: true, provider: "claudeCode", sessionId: "s1" }),
    payload,
  });
  assert.deepEqual(offlineRes, { ok: false, reason: "offline" });
  assert.equal(authCalls, 0);
  assert.equal(rpcCalls, 0);

  const cancelledRes = await submitNewSessionGuarded({
    enabled: true,
    online: true,
    authenticate: async () => ((authCalls += 1), false),
    promptMessage: "auth",
    cancelLabel: "cancel",
    request: async () => ((rpcCalls += 1), { accepted: true, provider: "claudeCode", sessionId: "s1" }),
    payload,
  });
  assert.deepEqual(cancelledRes, { ok: false, reason: "auth-cancelled" });
  assert.equal(authCalls, 1);
  assert.equal(rpcCalls, 0);

  const okRes = await submitNewSessionGuarded({
    enabled: true,
    online: true,
    authenticate: async () => ((authCalls += 1), true),
    promptMessage: "auth",
    cancelLabel: "cancel",
    request: async () => ((rpcCalls += 1), { accepted: true, provider: "claudeCode", sessionId: "s1", pending: true }),
    payload,
  });
  assert.equal(okRes.ok, true);
  assert.equal(authCalls, 2);
  assert.equal(rpcCalls, 1);
});

test("all error codes map to localized zh/en keys and retry seconds round up", () => {
  const codes = [
    "NEW_SESSION_NOT_ALLOWED",
    "DEVICE_NOT_ALLOWED",
    "DIR_NOT_ALLOWED",
    "DIR_CHANGED",
    "DIR_GONE",
    "DIR_NOT_TRUSTED",
    "AGENT_NOT_ALLOWED",
    "AGENT_NOT_INSTALLED",
    "PERMISSION_MODE_NOT_ALLOWED",
    "BAD_TEXT",
    "BAD_PARAMS",
    "RATE_LIMITED",
    "TOO_MANY_RUNNING",
    "SPAWN_FAILED",
    "DESKTOP_TOO_OLD",
    "PERMISSION_DENIED",
    "UNKNOWN_CODE",
  ];
  for (const code of codes) {
    const key = newSessionErrorTextKey(code);
    assert.ok(key in newSessionZh, `missing zh key for ${code}`);
    assert.ok(key in newSessionEn, `missing en key for ${code}`);
  }
  assert.deepEqual(Object.keys(newSessionZh).sort(), Object.keys(newSessionEn).sort());
  assert.equal(formatRetrySeconds(1), 1);
  assert.equal(formatRetrySeconds(25_100), 26);
  assert.equal(parseNewSessionLog({ entries: [{ at: 100, dirLabel: "Fuyu", provider: "claudeCode", permissionMode: "default", accepted: true, pending: false }] }).length, 1);
});

test("fake-desktop newsession modes reproduce off, on, deny-device, rate, spawn-fail, pending and old", async () => {
  const state = createState("normal", "Fake Mac");
  const handlers = createHandlers(state, { appended: () => undefined, sessions: () => undefined });
  const ctx = { deviceId: "dev-1" };

  assert.deepEqual(await handlers["agents.newSessionOptions"]({}, ctx), { allowed: false });
  const offStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-off" }, ctx);
  assert.equal(offStart.accepted, false);
  assert.equal(offStart.errorCode, "NEW_SESSION_NOT_ALLOWED");

  state.newSessionMode = "on";
  const onOpts = await handlers["agents.newSessionOptions"]({}, ctx);
  assert.equal(onOpts.allowed, true);
  assert.equal(onOpts.dirs.length, 2);
  await assert.rejects(() => handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-bad", path: "/etc" }, ctx), { code: "BAD_PARAMS" });
  const onStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "say hi", clientId: "c-on" }, ctx);
  assert.equal(onStart.accepted, true);
  assert.equal(onStart.provider, "claudeCode");
  assert.ok(onStart.sessionId);

  state.newSessionMode = "deny-device";
  assert.deepEqual(await handlers["agents.newSessionOptions"]({}, ctx), { allowed: false });
  const denyStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-deny" }, ctx);
  assert.equal(denyStart.errorCode, "DEVICE_NOT_ALLOWED");

  state.newSessionMode = "rate";
  const rateStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-rate" }, ctx);
  assert.equal(rateStart.errorCode, "RATE_LIMITED");
  assert.equal(rateStart.retryAfterMs, 25_000);

  state.newSessionMode = "spawn-fail";
  const failStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-fail" }, ctx);
  assert.equal(failStart.errorCode, "SPAWN_FAILED");

  state.newSessionMode = "pending";
  const pendingStart = await handlers["agents.newSession"]({ dirId: "dir-fuyu", provider: "claudeCode", text: "hi", clientId: "c-pending" }, ctx);
  assert.equal(pendingStart.accepted, true);
  assert.equal(pendingStart.pending, true);

  const oldState = createState("old", "Old Mac");
  const oldHandlers = createHandlers(oldState, { appended: () => undefined, sessions: () => undefined });
  const oldAbout = await oldHandlers["desktop.about"]({}, ctx);
  assert.ok(!oldAbout.features.includes("agents.newSession"));
  await assert.rejects(() => oldHandlers["agents.newSessionOptions"]({}, ctx), { code: "UNKNOWN_METHOD" });
});
