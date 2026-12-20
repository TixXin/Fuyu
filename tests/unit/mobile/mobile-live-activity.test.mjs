import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import "./phoneRuntime.mjs";
import {
  createIdentity,
  derivePushKey,
  openLivePush,
  openPush,
  sealLivePush,
  sealPush,
} from "../../../packages/mobile-client/src/index.mjs";

const {
  acceptLiveOrder,
  buildPreviewSteps,
  decideLiveTransition,
  normalizeLiveCategory,
  selectPhoneLiveState,
} = await import("../../../src/mobile/src/push/liveActivityModel.ts");
const { livePrefsOf, readPrefs, withLivePrefs } = await import("../../../src/mobile/src/push/prefs.ts");

const root = fileURLToPath(new URL("../../..", import.meta.url));

test("selectPhoneLiveState prioritizes approvals over yourTurn and oldest working, never muting approvals", () => {
  const now = 1_770_000_000_000;
  const sessions = [
    { provider: "codex", sessionId: "s-work-new", title: "Newer task", light: "working", turnStartedAt: now - 10_000, activityKind: "reading" },
    { provider: "claudeCode", sessionId: "s-work-old", title: "Older task", light: "working", turnStartedAt: now - 90_000, activityKind: "running" },
    { provider: "cursor", sessionId: "s-turn", title: "Needs reply", light: "yourTurn", updatedAt: now - 5_000 },
  ];

  const turnPick = selectPhoneLiveState({ desktopName: "Studio Mac", sessions, level: "basic", now });
  assert.equal(turnPick?.state, "yourTurn");
  assert.equal(turnPick?.sessionId, "s-turn");
  assert.equal(turnPick?.count, 2);
  assert.equal(turnPick?.title, undefined);

  const mutedTurnPick = selectPhoneLiveState({
    desktopName: "Studio Mac",
    sessions,
    mutedSessions: [{ provider: "cursor", sessionId: "s-turn" }],
    level: "title",
    now,
  });
  assert.equal(mutedTurnPick?.state, "working");
  assert.equal(mutedTurnPick?.sessionId, "s-work-old");
  assert.equal(mutedTurnPick?.category, "running");
  assert.equal(mutedTurnPick?.count, 1);
  assert.equal(mutedTurnPick?.title, "Older task");

  const approvalPick = selectPhoneLiveState({
    desktopName: "Studio Mac",
    sessions: [
      ...sessions,
      { provider: "claudeCode", sessionId: "s-muted-wait", title: "Sensitive", light: "needs", pendingApprovals: 1 },
    ],
    approvals: [{ id: 77, kind: "question", agent: "claudeCode", sessionId: "s-muted-wait" }],
    mutedSessions: [{ provider: "claudeCode", sessionId: "s-muted-wait" }],
    level: "basic",
    now,
  });
  assert.equal(approvalPick?.state, "question");
  assert.equal(approvalPick?.screen, "approval");
  assert.equal(approvalPick?.approvalId, "77");
  assert.equal(approvalPick?.title, undefined);
});

test("selectPhoneLiveState emits error only when previously active and falls back unknown category to working", () => {
  const now = 1_770_000_000_000;
  assert.equal(normalizeLiveCategory("editing"), "editing");
  assert.equal(normalizeLiveCategory("unknown_tool"), "working");

  const failedOnly = [{ provider: "claudeCode", sessionId: "s-fail", title: "Fail", light: "failed" }];
  assert.equal(selectPhoneLiveState({ desktopName: "Mac", sessions: failedOnly, level: "basic", now, wasActive: false }), null);
  const afterActive = selectPhoneLiveState({ desktopName: "Mac", sessions: failedOnly, level: "basic", now, wasActive: true });
  assert.equal(afterActive?.state, "error");
});

test("decideLiveTransition starts only in foreground, updates only on signature change, and ends cleanly", () => {
  const snap = {
    state: "working",
    agent: "Claude Code",
    provider: "claudeCode",
    sessionId: "s1",
    category: "reading",
    count: 0,
    startedAt: 1000,
    computer: "Mac",
    screen: "session",
    signature: "sig-1",
  };
  assert.equal(decideLiveTransition({ appActive: false, enabled: true, supported: true, currentActive: false, lastSignature: null, next: snap }), "noop");
  assert.equal(decideLiveTransition({ appActive: true, enabled: true, supported: true, currentActive: false, lastSignature: null, next: snap }), "start");
  assert.equal(decideLiveTransition({ appActive: true, enabled: true, supported: true, currentActive: true, lastSignature: "sig-1", next: snap }), "noop");
  assert.equal(decideLiveTransition({ appActive: true, enabled: true, supported: true, currentActive: true, lastSignature: "sig-0", next: snap }), "update");
  assert.equal(decideLiveTransition({ appActive: true, enabled: false, supported: true, currentActive: true, lastSignature: "sig-1", next: snap }), "end-immediate");
  assert.equal(decideLiveTransition({ appActive: true, enabled: false, supported: true, currentActive: false, lastSignature: null, next: snap }), "end-immediate");
  assert.equal(decideLiveTransition({ appActive: false, enabled: true, supported: true, currentActive: true, lastSignature: "sig-1", next: null }), "end-done");
  assert.equal(decideLiveTransition({ appActive: false, enabled: true, supported: true, currentActive: true, lastSignature: "sig-1", next: { ...snap, state: "error" } }), "end-error");
});

test("buildPreviewSteps covers all four stages and respects basic vs title privacy level", () => {
  const now = 1_770_000_000_000;
  const basic = buildPreviewSteps({ desktopId: "d1", computer: "My Mac", level: "basic", demoTitle: "Secret title", now });
  assert.deepEqual(basic.map((step) => step.stage), ["start", "update", "waiting", "done"]);
  assert.equal(basic.every((step) => step.payload.title === undefined), true);
  assert.equal(basic[0].payload.usePushToken, false);

  const titled = buildPreviewSteps({ desktopId: "d1", computer: "My Mac", level: "title", demoTitle: "Fix button", now });
  assert.equal(titled[0].payload.title, "Fix button");
});

test("fuyu.push.v1 prefs remain backward compatible when live field is absent", () => {
  const legacy = readPrefs({ version: 2, enabled: true, asked: true, keepAlive: true, kinds: { d1: { approval: true, attention: true, done: false, error: true } } });
  assert.deepEqual(livePrefsOf(legacy, "d1"), { enabled: true, level: "basic" });
  const updated = readPrefs({ ...legacy, ...withLivePrefs(legacy, "d1", { enabled: false, level: "title" }) });
  assert.deepEqual(livePrefsOf(updated, "d1"), { enabled: false, level: "title" });
  assert.deepEqual(livePrefsOf(updated, "d2"), { enabled: true, level: "basic" });
});

test("sealLivePush encrypts live state with device-bound AAD and rejects wrong device or bad fields", async () => {
  const desktop = await createIdentity();
  const phone = await createIdentity();
  const key = await derivePushKey(desktop.keys.privateKey, phone.publicKey);
  const phoneKey = await derivePushKey(phone.keys.privateKey, desktop.publicKey);

  const envelope = await sealLivePush({
    key,
    desktopId: "desk-12345678",
    deviceId: "phone-12345678",
    payload: {
      ts: 1_770_000_000_000,
      state: "working",
      agent: "Claude Code",
      category: "editing",
      count: 1,
      startedAt: 1_769_999_900_000,
      computer: "Work Mac",
    },
  });
  const opened = await openLivePush({ key: phoneKey, deviceId: "phone-12345678", envelope });
  assert.equal(opened.agent, "Claude Code");
  assert.equal(opened.category, "editing");
  assert.equal(opened.computer, "Work Mac");

  await assert.rejects(() => openLivePush({ key: phoneKey, deviceId: "other-phone-99", envelope }), { code: "DECRYPT" });
  await assert.rejects(() => sealLivePush({
    key,
    desktopId: "desk-12345678",
    deviceId: "phone-12345678",
    payload: { ts: 1, state: "bogus", agent: "Claude", category: "reading", count: 0, startedAt: 1, computer: "Mac" },
  }), { code: "BAD_PAYLOAD" });
});

test("iOS FuyuLiveAttributes.swift stays byte-identical between widget target and native module", () => {
  const widgetCopy = readFileSync(`${root}src/mobile/targets/live/FuyuLiveAttributes.swift`, "utf8").replace(/\r\n/g, "\n");
  const moduleCopy = readFileSync(`${root}src/mobile/modules/fuyu-push/ios/FuyuLiveAttributes.swift`, "utf8").replace(/\r\n/g, "\n");
  assert.equal(widgetCopy, moduleCopy);

  const targetConfig = JSON.parse(readFileSync(`${root}src/mobile/targets/live/expo-target.config.json`, "utf8"));
  assert.equal(targetConfig.type, "widget");
  assert.equal(targetConfig.deploymentTarget, "16.4");
  assert.deepEqual(targetConfig.entitlements["keychain-access-groups"], ["$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared"]);
});

test("phone local live activity redacts secrets in session title identically to desktop push redaction", () => {
  const now = 1_770_000_000_000;
  const picked = selectPhoneLiveState({
    desktopName: "Studio Mac",
    sessions: [
      {
        provider: "claudeCode",
        sessionId: "s-sec",
        title: "Fix sk-ant-1234567890abcdef12345 auth",
        light: "working",
        turnStartedAt: now - 5_000,
        activityKind: "editing",
      },
    ],
    level: "title",
    now,
  });
  assert.ok(picked?.title?.includes("[REDACTED]"));
  assert.equal(picked?.title?.includes("sk-ant-"), false);
});

test("live push envelope uses domain-separated AAD and cannot be opened as a regular push or vice versa", async () => {
  const desktop = await createIdentity();
  const phone = await createIdentity();
  const key = await derivePushKey(desktop.keys.privateKey, phone.publicKey);
  const phoneKey = await derivePushKey(phone.keys.privateKey, desktop.publicKey);

  const regular = await sealPush({
    key,
    desktopId: "desk-12345678",
    deviceId: "phone-12345678",
    payload: { id: "notice-123456", ts: 1_770_000_000_000, kind: "done", title: "Done", body: "Finished" },
  });
  await assert.rejects(() => openLivePush({ key: phoneKey, deviceId: "phone-12345678", envelope: regular }), { code: "DECRYPT" });

  const live = await sealLivePush({
    key,
    desktopId: "desk-12345678",
    deviceId: "phone-12345678",
    payload: {
      ts: 1_770_000_000_000,
      state: "working",
      agent: "Claude Code",
      category: "running",
      count: 0,
      startedAt: 1_769_999_900_000,
      computer: "Mac",
    },
  });
  await assert.rejects(() => openPush({ key: phoneKey, deviceId: "phone-12345678", envelope: live }), { code: "DECRYPT" });
});

test("acceptLiveOrder drops out-of-order updates by seq and falls back to ts, allowing forced local restart", () => {
  const s1 = acceptLiveOrder({ seq: 0, ts: 0 }, { seq: 5, ts: 1000 });
  assert.equal(s1.accepted, true);
  assert.deepEqual(s1.state, { seq: 5, ts: 1000 });

  const staleSeq = acceptLiveOrder(s1.state, { seq: 4, ts: 2000 });
  assert.equal(staleSeq.accepted, false);

  const dupSeq = acceptLiveOrder(s1.state, { seq: 5, ts: 2000 });
  assert.equal(dupSeq.accepted, false);

  const nextSeq = acceptLiveOrder(s1.state, { seq: 6, ts: 1500 });
  assert.equal(nextSeq.accepted, true);
  assert.deepEqual(nextSeq.state, { seq: 6, ts: 1500 });

  const noSeqOlderTs = acceptLiveOrder({ seq: 0, ts: 5000 }, { ts: 4000 });
  assert.equal(noSeqOlderTs.accepted, false);

  const forced = acceptLiveOrder(nextSeq.state, { seq: 1, ts: 900 }, true);
  assert.equal(forced.accepted, true);
  assert.deepEqual(forced.state, { seq: 1, ts: 900 });
});
