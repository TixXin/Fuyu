import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { parsePushTarget, planOpen, targetFromNotificationData, targetParams } = await import("../../../src/mobile/src/push/deepLink.ts");
const { pendingTotal, planCleanup } = await import("../../../src/mobile/src/push/cleanup.ts");

const DESK = "desk-push-test-01";

test("a link is only accepted when every part has the shape the app itself produces", () => {
  assert.deepEqual(parsePushTarget({ desktopId: DESK, screen: "approval", approvalId: "7", provider: "claude", sessionId: "s-1" }), { desktopId: DESK, screen: "approval", approvalId: "7", provider: "claude", sessionId: "s-1" });
  assert.deepEqual(parsePushTarget({ desktopId: DESK, screen: "session", provider: "codex", sessionId: "abc:def/1" }), { desktopId: DESK, screen: "session", provider: "codex", sessionId: "abc:def/1" });
  assert.deepEqual(parsePushTarget({ desktopId: [DESK, "x"], screen: ["home"] }), { desktopId: DESK, screen: "home" });
  for (const bad of [null, "text", {}, { desktopId: "../etc" }, { desktopId: "short" }, { desktopId: `${DESK}?x=1` }, { desktopId: "a".repeat(200) }]) assert.equal(parsePushTarget(bad), null);
  assert.equal(parsePushTarget({ desktopId: DESK, screen: "approve-everything" }).screen, "home");
  assert.equal(parsePushTarget({ desktopId: DESK, screen: "approval", approvalId: "7; decide" }).screen, "home");
  assert.equal(parsePushTarget({ desktopId: DESK, screen: "approval", approvalId: "-1" }).screen, "home");
  assert.equal(parsePushTarget({ desktopId: DESK, screen: "session", provider: "claude" }).screen, "home");
  assert.equal(parsePushTarget({ desktopId: DESK, screen: "session", provider: "cl aude", sessionId: "s" }).screen, "home");
  assert.deepEqual(parsePushTarget({ desktopId: DESK, screen: "approval", approvalId: "3", sessionId: "<script>", provider: "claude" }), { desktopId: DESK, screen: "approval", approvalId: "3" });
});

test("notification data is read flat or nested under body, and round trips through link parameters", () => {
  const flat = { desktopId: DESK, screen: "approval", approvalId: "9" };
  assert.deepEqual(targetFromNotificationData(flat), parsePushTarget(flat));
  assert.deepEqual(targetFromNotificationData({ body: flat, other: 1 }), parsePushTarget(flat));
  assert.equal(targetFromNotificationData(undefined), null);
  assert.equal(targetFromNotificationData({ title: "hello" }), null);
  const target = parsePushTarget({ desktopId: DESK, screen: "session", provider: "claude", sessionId: "s1" });
  assert.deepEqual(parsePushTarget(targetParams(target)), target);
});

test("opening a link only ever navigates: handled approvals say so, offline computers say so, strangers go home", () => {
  const approval = parsePushTarget({ desktopId: DESK, screen: "approval", approvalId: "7" });
  assert.deepEqual(planOpen(approval, { paired: true, online: true, waiting: [7, 8] }), { route: "approvals", notice: null });
  assert.deepEqual(planOpen(approval, { paired: true, online: true, waiting: [8] }), { route: "approvals", notice: "handled" });
  assert.deepEqual(planOpen(approval, { paired: true, online: true, waiting: [] }), { route: "approvals", notice: "handled" });
  assert.deepEqual(planOpen(approval, { paired: true, online: false, waiting: null }), { route: "approvals", notice: "offline" });
  assert.deepEqual(planOpen(approval, { paired: true, online: true, waiting: null }), { route: "approvals", notice: "offline" });
  assert.deepEqual(planOpen(approval, { paired: false, online: true, waiting: [7] }), { route: "home" });
  assert.deepEqual(planOpen(null, { paired: true, online: true, waiting: [7] }), { route: "home" });
  const session = parsePushTarget({ desktopId: DESK, screen: "session", provider: "claude", sessionId: "s1" });
  assert.deepEqual(planOpen(session, { paired: true, online: false, waiting: null }), { route: "session", params: { desktopId: DESK, provider: "claude", sessionId: "s1" } });
  assert.deepEqual(planOpen(parsePushTarget({ desktopId: DESK }), { paired: true, online: true, waiting: [] }), { route: "home" });
  for (const plan of [planOpen(approval, { paired: true, online: true, waiting: [7] }), planOpen(session, { paired: true, online: true, waiting: [] })]) assert.ok(["home", "approvals", "session"].includes(plan.route));
});

test("opening the app clears notifications that no longer wait for anything and sets the badge to the real count", () => {
  const presented = [
    { id: "a", data: { body: { desktopId: DESK, screen: "approval", approvalId: "1" } } },
    { id: "b", data: { body: { desktopId: DESK, screen: "approval", approvalId: "2" } } },
    { id: "c", data: { body: { desktopId: DESK } } },
    { id: "d", data: { body: { desktopId: DESK, screen: "session", provider: "claude", sessionId: "s1" } } },
    { id: "e", data: { body: { desktopId: "desk-other-offline", screen: "approval", approvalId: "5" } } },
    { id: "f", data: undefined },
  ];
  const plan = planCleanup(presented, { known: { [DESK]: [2, 3] }, paired: [DESK, "desk-other-offline"] }, false);
  assert.deepEqual(plan.dismiss.sort(), ["a", "c"]);
  assert.deepEqual([plan.dismissAll, plan.badge], [false, 2]);
  assert.equal(pendingTotal({ x: [1, 2], y: [3] }), 3);
});

test("nothing pending clears the badge, and on android everything is cleared only when every computer answered", () => {
  const known = { [DESK]: [] };
  assert.deepEqual(planCleanup([], { known, paired: [DESK] }, true), { dismiss: [], dismissAll: true, badge: 0 });
  assert.deepEqual(planCleanup([], { known, paired: [DESK, "desk-two-offline"] }, true), { dismiss: [], dismissAll: false, badge: 0 });
  assert.deepEqual(planCleanup([], { known, paired: [DESK] }, false).dismissAll, false);
  assert.deepEqual(planCleanup([], { known: {}, paired: [] }, true), { dismiss: [], dismissAll: false, badge: 0 });
  assert.equal(planCleanup([], { known: {}, paired: [DESK] }, false).badge, null);
});
