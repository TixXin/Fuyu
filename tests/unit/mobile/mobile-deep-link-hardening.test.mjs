import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { folderName } = await import("../../../src/mobile/src/ui/agents.ts");
const { formatSessionSubtitle, resolveSessionTitle } = await import("../../../src/mobile/src/ui/session/sessionControl.ts");
const { parsePushTarget } = await import("../../../src/mobile/src/push/deepLink.ts");
const {
  DEMO_BLOCKED_ROUTES,
  firstParam,
  isDemoBlockedRoute,
  normalizePluginCardParams,
  normalizeSessionParams,
} = await import("../../../src/mobile/src/core/routeParams.ts");

test("firstParam and route normalizers sanitize duplicates, control chars, oversized inputs, and wrong types", () => {
  assert.equal(firstParam(["first", "second"]), "first");
  assert.equal(firstParam(["  hi\u0000\u0007\n  ", "other"]), "hi");
  assert.equal(firstParam("x".repeat(500), 32)?.length, 32);
  assert.equal(firstParam(123), undefined);
  assert.equal(firstParam({ a: 1 }), undefined);
  assert.equal(firstParam(["   ", "second"]), undefined);

  const session = normalizeSessionParams({
    desktopId: ["desk-1", "desk-2"],
    provider: ["codex", "claudeCode"],
    sessionId: ["s-1", "s-2"],
    title: ["Title A", "Title B"],
    light: ["working", "done"],
    cwd: ["/repo/one", "/repo/two"],
  });
  assert.deepEqual(session, {
    desktopId: "desk-1",
    provider: "codex",
    sessionId: "s-1",
    title: "Title A",
    light: "working",
    cwd: "/repo/one",
  });

  const malformed = normalizeSessionParams({
    desktopId: 99,
    provider: null,
    sessionId: {},
    title: "t".repeat(1000),
    cwd: "c".repeat(1000),
  });
  assert.equal(malformed.desktopId, undefined);
  assert.equal(malformed.provider, "");
  assert.equal(malformed.sessionId, "");
  assert.equal(malformed.title?.length, 200);
  assert.equal(malformed.cwd?.length, 512);

  assert.deepEqual(
    normalizePluginCardParams({ plugin: ["@a/b", "@c/d"], surface: ["card", "other"] }),
    { plugin: "@a/b", surface: "card" },
  );
  assert.deepEqual(normalizePluginCardParams({ plugin: 1, surface: ["s".repeat(300)] }), {
    plugin: undefined,
    surface: "s".repeat(80),
  });
});

test("demo-blocked route table covers every real-config route", () => {
  for (const route of ["/notifications", "/self-host", "/computers", "/scan"]) {
    assert.ok(DEMO_BLOCKED_ROUTES.includes(route));
    assert.equal(isDemoBlockedRoute(route), true);
    assert.equal(isDemoBlockedRoute(`${route}/?foo=bar`), true);
  }
  assert.equal(isDemoBlockedRoute("/"), false);
  assert.equal(isDemoBlockedRoute("/session?provider=codex&sessionId=1"), false);
});

test("session title and subtitle helpers never throw on duplicate arrays, oversized strings, or wrong types", () => {
  assert.equal(resolveSessionTitle(["first", "second"], null, "Untitled"), "first");
  assert.equal(resolveSessionTitle(12345, null, "Untitled"), "Untitled");
  assert.equal(resolveSessionTitle({ bad: true }, null, "Untitled"), "Untitled");
  assert.equal(resolveSessionTitle("a".repeat(2000), null, "Untitled").length <= 200, true);

  assert.equal(folderName(["/tmp/alpha", "/tmp/beta"]), "alpha");
  assert.equal(folderName(42), null);
  assert.equal(folderName({}), null);
  assert.equal(
    formatSessionSubtitle({ agent: "Codex", cwd: ["/work/repo-a", "/work/repo-b"], showComputer: false }),
    "Codex · repo-a",
  );
});

test("push deep link parser handles repeated arrays, wrong types, and oversized values safely", () => {
  const huge = "a".repeat(100_000);
  assert.equal(parsePushTarget({ desktopId: huge, screen: "approval" }), null);
  assert.equal(parsePushTarget({ desktopId: ["desk-push-test-01", "desk-push-test-02"], screen: ["session", "approval"], provider: ["codex", "claude"], sessionId: ["s1", "s2"] })?.screen, "session");
  assert.equal(parsePushTarget({ desktopId: "desk-push-test-01", screen: "session", provider: 123, sessionId: {} })?.screen, "home");
  assert.equal(parsePushTarget({ desktopId: "desk-push-test-01", screen: "approval", approvalId: [huge] })?.screen, "home");
});
