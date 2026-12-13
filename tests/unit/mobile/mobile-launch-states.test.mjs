import assert from "node:assert/strict";
import test from "node:test";
import { resolveApprovalsState } from "../../../src/mobile/src/ui/approvals/approvalsState.ts";
import { isSurfacesUnsupported, readDesktopAbout, resolveComputerViewState } from "../../../src/mobile/src/ui/computer/computerState.ts";
import {
  filterSessions,
  isRevokedError,
  matchesSessionQuery,
  resolveComputerFooterState,
  resolveMultiHomeState,
  resolveMultiOfflineBanner,
  resolveSingleHomeState,
  resolveSingleOfflineNotice,
  SESSION_SEARCH_THRESHOLD,
  shouldShowSessionSearch,
} from "../../../src/mobile/src/ui/home/homeState.ts";
import { attentionBySession, NO_ATTENTION, resolveSessionAttention, resolveSessionRowLabel } from "../../../src/mobile/src/ui/home/sessionMeta.ts";

test("approvals never show empty when offline, failing, timed out, or outdated", () => {
  const singleOnline = [{ id: "d1", state: "online" }];
  const singleOffline = [{ id: "d1", state: "offline" }];
  const singleConnecting = [{ id: "d1", state: "connecting" }];

  assert.deepEqual(
    resolveApprovalsState({ computers: singleOffline, approvalsCount: 0, byDesktop: { d1: { approvals: [] } }, failed: {}, timedOut: {} }),
    { kind: "offline", connecting: false },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleConnecting, approvalsCount: 0, byDesktop: {}, failed: {}, timedOut: {} }),
    { kind: "offline", connecting: true },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleOnline, approvalsCount: 0, byDesktop: { d1: { approvals: [] } }, failed: { d1: "FAILED" }, timedOut: {} }),
    { kind: "error", timedOut: false },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleOnline, approvalsCount: 0, byDesktop: {}, failed: {}, timedOut: { d1: true } }),
    { kind: "error", timedOut: true },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleOnline, approvalsCount: 0, byDesktop: {}, failed: { d1: "UNKNOWN_METHOD" }, timedOut: {} }),
    { kind: "outdated" },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleOnline, approvalsCount: 0, byDesktop: {}, failed: {}, timedOut: {} }),
    { kind: "loading" },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: singleOnline, approvalsCount: 0, byDesktop: { d1: { approvals: [] } }, failed: {}, timedOut: {} }),
    { kind: "empty" },
  );
});

test("approvals warn when some computers are offline or failed in multi-computer setups", () => {
  const fleet = [
    { id: "d1", state: "online" },
    { id: "d2", state: "offline" },
  ];
  assert.deepEqual(
    resolveApprovalsState({ computers: fleet, approvalsCount: 0, byDesktop: { d1: { approvals: [] } }, failed: {}, timedOut: {} }),
    { kind: "empty-partial-offline", offlineCount: 1 },
  );
  assert.deepEqual(
    resolveApprovalsState({ computers: fleet, approvalsCount: 2, byDesktop: { d1: { approvals: [] } }, failed: {}, timedOut: {} }),
    { kind: "ready", banner: { type: "partial-offline", count: 1 } },
  );
  const bothOnline = [
    { id: "d1", state: "online" },
    { id: "d2", state: "online" },
  ];
  assert.deepEqual(
    resolveApprovalsState({ computers: bothOnline, approvalsCount: 1, byDesktop: { d1: { approvals: [] } }, failed: { d2: "FAILED" }, timedOut: {} }),
    { kind: "ready", banner: { type: "partial-error", count: 1 } },
  );
});

test("session attention separates question prompts from permission approvals", () => {
  const map = attentionBySession([
    { sessionId: "s-ask", kind: "question" },
    { sessionId: "s-need", kind: "permission" },
    { sessionId: "s-mix", kind: "permission" },
    { sessionId: "s-mix", kind: "question" },
  ]);
  assert.deepEqual(resolveSessionAttention("s-ask", true, map, 1), { total: 1, permissions: 0, questions: 1, mode: "question" });
  assert.deepEqual(resolveSessionAttention("s-need", true, map, 1), { total: 1, permissions: 1, questions: 0, mode: "permission" });
  assert.deepEqual(resolveSessionAttention("s-mix", true, map, 2), { total: 2, permissions: 1, questions: 1, mode: "mixed" });
  assert.deepEqual(resolveSessionAttention("s-none", true, map, 0), { total: 0, permissions: 0, questions: 0, mode: "none" });
  assert.deepEqual(resolveSessionAttention("s-early", false, new Map(), 2), { total: 2, permissions: 2, questions: 0, mode: "permission" });
});

test("home single and multi states surface errors, timeouts, outdated bridges, empty, and all-offline", () => {
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: false, sessionCount: 0, error: null, timedOut: false }), { kind: "loading" });
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: false, sessionCount: 0, error: "FAILED", timedOut: false }), { kind: "error", timedOut: false });
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: false, sessionCount: 0, error: null, timedOut: true }), { kind: "error", timedOut: true });
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: false, sessionCount: 0, error: "UNKNOWN_METHOD", timedOut: false }), { kind: "outdated" });
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: true, sessionCount: 0, error: null, timedOut: false }), { kind: "empty" });
  assert.deepEqual(resolveSingleHomeState({ online: true, hasAnswer: true, sessionCount: 3, error: "FAILED", timedOut: false }), { kind: "ready", refreshError: "error" });
  assert.deepEqual(resolveSingleHomeState({ online: false, hasAnswer: false, sessionCount: 0, error: null, timedOut: false }), { kind: "offline" });

  assert.deepEqual(resolveMultiHomeState({ computers: [{ state: "offline" }, { state: "offline" }], hasAnySessions: false }), { kind: "all-offline", connecting: false });
  assert.deepEqual(resolveMultiHomeState({ computers: [{ state: "connecting" }, { state: "offline" }], hasAnySessions: false }), { kind: "all-offline", connecting: true });
  assert.deepEqual(resolveMultiHomeState({ computers: [{ state: "online" }, { state: "offline" }], hasAnySessions: false }), { kind: "list" });

  assert.equal(resolveComputerFooterState({ live: true, known: false, sessionCount: 0, error: null, timedOut: false }), "loading");
  assert.equal(resolveComputerFooterState({ live: true, known: false, sessionCount: 0, error: "FAILED", timedOut: false }), "error");
  assert.equal(resolveComputerFooterState({ live: true, known: false, sessionCount: 0, error: null, timedOut: true }), "timeout");
  assert.equal(resolveComputerFooterState({ live: true, known: false, sessionCount: 0, error: "UNKNOWN_METHOD", timedOut: false }), "outdated");
  assert.equal(resolveComputerFooterState({ live: false, known: false, sessionCount: 0, error: null, timedOut: false }), "offline");
  assert.equal(resolveComputerFooterState({ live: true, known: true, sessionCount: 0, error: null, timedOut: false }), "empty");
  assert.equal(resolveComputerFooterState({ live: true, known: true, sessionCount: 2, error: null, timedOut: false }), "none");
  assert.equal(resolveComputerFooterState({ live: false, known: false, sessionCount: 0, error: null, timedOut: false, revoked: true }), "none");
});

test("offline session rows show generic needs-action instead of permission-only approval label (L-47)", () => {
  assert.deepEqual(
    resolveSessionRowLabel({
      online: false,
      beforeOffline: true,
      light: "needs",
      lightStateKey: "stateNeeds",
      wasBusyBeforeOffline: true,
      attention: NO_ATTENTION,
      minutes: null,
    }),
    { state: { kind: "beforeOffline", stateKey: "sessionsNeedsAction" }, badge: { kind: "none" } },
  );
  assert.deepEqual(
    resolveSessionRowLabel({
      online: false,
      beforeOffline: false,
      light: "needs",
      lightStateKey: "stateNeeds",
      wasBusyBeforeOffline: true,
      attention: NO_ATTENTION,
      minutes: null,
    }),
    { state: { kind: "key", key: "sessionsNeedsAction" }, badge: { kind: "none" } },
  );
  assert.deepEqual(
    resolveSessionRowLabel({
      online: false,
      beforeOffline: false,
      light: "needs",
      lightStateKey: "stateNeeds",
      wasBusyBeforeOffline: true,
      attention: { total: 2, permissions: 2, questions: 0, mode: "permission" },
      minutes: null,
    }),
    { state: { kind: "key", key: "sessionsNeedsAction" }, badge: { kind: "mixed", count: 2 } },
  );
  assert.deepEqual(
    resolveSessionRowLabel({
      online: true,
      beforeOffline: false,
      light: "yourTurn",
      lightStateKey: "stateYourTurn",
      wasBusyBeforeOffline: true,
      attention: { total: 1, permissions: 0, questions: 1, mode: "question" },
      minutes: null,
    }),
    { state: { kind: "key", key: "sessionsNeedsAnswer" }, badge: { kind: "questions", count: 1 } },
  );
});

test("revoked pairing and all-offline multi-computer banners resolve distinctly (L-48, L-49)", () => {
  assert.equal(isRevokedError("NOT_PAIRED"), true);
  assert.equal(isRevokedError("NO_LINK"), false);

  assert.deepEqual(resolveSingleOfflineNotice({ state: "online", error: null, connectingSlow: false }), { kind: "none" });
  assert.deepEqual(resolveSingleOfflineNotice({ state: "connecting", error: null, connectingSlow: true }), { kind: "connecting", slow: true });
  assert.deepEqual(resolveSingleOfflineNotice({ state: "offline", error: "NOT_PAIRED", connectingSlow: false }), { kind: "revoked" });
  assert.deepEqual(resolveSingleOfflineNotice({ state: "offline", error: "NO_LINK", connectingSlow: false }), { kind: "offline" });

  assert.deepEqual(resolveMultiOfflineBanner([{ state: "online", error: null }, { state: "offline", error: "NOT_PAIRED" }]), { kind: "none" });
  assert.deepEqual(resolveMultiOfflineBanner([{ state: "connecting", error: null }, { state: "offline", error: null }]), { kind: "connecting" });
  assert.deepEqual(resolveMultiOfflineBanner([{ state: "offline", error: "NOT_PAIRED" }, { state: "offline", error: "NOT_PAIRED" }]), { kind: "all-revoked" });
  assert.deepEqual(resolveMultiOfflineBanner([{ state: "offline", error: "NOT_PAIRED" }, { state: "offline", error: "NO_LINK" }]), { kind: "offline", revokedCount: 1 });
  assert.deepEqual(resolveMultiOfflineBanner([{ state: "offline", error: null }, { state: "offline", error: null }]), { kind: "offline", revokedCount: 0 });
});

test("session search appears above threshold and matches title, project folder, and agent name", () => {
  assert.equal(shouldShowSessionSearch(SESSION_SEARCH_THRESHOLD, ""), false);
  assert.equal(shouldShowSessionSearch(SESSION_SEARCH_THRESHOLD + 1, ""), true);
  assert.equal(shouldShowSessionSearch(2, "codex"), true);

  const list = [
    { title: "修复副屏缩放", cwd: "/Users/demo/fuyu", provider: "claudeCode", remoteHost: null },
    { title: "api migration", cwd: "/Users/demo/backend", provider: "codex", remoteHost: "devbox" },
    { title: null, cwd: "C:\\Users\\demo\\notes", provider: "gemini", remoteHost: null },
  ];
  assert.equal(matchesSessionQuery(list[0], "副屏"), true);
  assert.equal(matchesSessionQuery(list[0], "claude fuyu"), true);
  assert.equal(matchesSessionQuery(list[1], "CODEX backend"), true);
  assert.equal(matchesSessionQuery(list[1], "devbox"), true);
  assert.equal(matchesSessionQuery(list[2], "gemini notes"), true);
  assert.equal(matchesSessionQuery(list[2], "codex"), false);
  assert.deepEqual(
    filterSessions(list, "claude").map((item) => item.provider),
    ["claudeCode"],
  );
});

test("computer page detects outdated bridge from desktop.about and error codes, and detects blocked surfaces", () => {
  const oldAbout = readDesktopAbout({ protocol: 1, methods: ["desktop.about", "agents.sessions"] });
  const newAbout = readDesktopAbout({ protocol: 1, methods: ["desktop.about", "surfaces.list"] });
  assert.equal(isSurfacesUnsupported(oldAbout, null), true);
  assert.equal(isSurfacesUnsupported(newAbout, "UNKNOWN_METHOD"), true);
  assert.equal(isSurfacesUnsupported(newAbout, "FAILED"), false);

  assert.deepEqual(
    resolveComputerViewState({ online: true, connecting: false, surfaces: null, error: null, timedOut: false, about: oldAbout }),
    { kind: "outdated" },
  );
  assert.deepEqual(
    resolveComputerViewState({ online: true, connecting: false, surfaces: null, error: "FAILED", timedOut: false, about: newAbout }),
    { kind: "error", timedOut: false },
  );
  assert.deepEqual(
    resolveComputerViewState({ online: true, connecting: false, surfaces: null, error: null, timedOut: true, about: newAbout }),
    { kind: "error", timedOut: true },
  );
  assert.deepEqual(
    resolveComputerViewState({ online: false, connecting: false, surfaces: null, error: null, timedOut: false, about: null }),
    { kind: "offline" },
  );
  assert.deepEqual(
    resolveComputerViewState({ online: false, connecting: true, surfaces: null, error: null, timedOut: false, about: null }),
    { kind: "connecting" },
  );

  const mk = (plugin, surface, read) => ({
    plugin,
    surface,
    title: null,
    card: null,
    methods: [],
    events: [],
    allowed: { read, write: false, control: false },
    updatedAt: null,
    error: null,
  });
  assert.deepEqual(
    resolveComputerViewState({
      online: true,
      connecting: false,
      surfaces: [mk("builtin:media", "media", false), mk("builtin:timers", "timers", false)],
      error: null,
      timedOut: false,
      about: newAbout,
    }),
    { kind: "ready", refreshError: null, partialOld: false, allBlocked: true, empty: false },
  );
  assert.deepEqual(
    resolveComputerViewState({
      online: true,
      connecting: false,
      surfaces: [mk("builtin:clipboard", "clipboard", true)],
      error: null,
      timedOut: false,
      about: newAbout,
    }),
    { kind: "ready", refreshError: null, partialOld: true, allBlocked: false, empty: false },
  );
  assert.deepEqual(
    resolveComputerViewState({
      online: true,
      connecting: false,
      surfaces: [],
      error: null,
      timedOut: false,
      about: newAbout,
    }),
    { kind: "ready", refreshError: null, partialOld: false, allBlocked: false, empty: true },
  );
});
