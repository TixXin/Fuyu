import assert from "node:assert/strict";
import test from "node:test";
import "./phoneRuntime.mjs";

const { createDemoClient, DEMO_DESKTOP_ID } = await import("../../../src/mobile/src/core/demo/index.ts");
const { ResumeLog } = await import("../../../src/mobile/src/core/resumeLog.ts");
const { BUILTINS } = await import("../../../src/mobile/src/core/surfaces.ts");
const { TransferHub } = await import("../../../src/mobile/src/core/transferHub.ts");
const { en } = await import("../../../src/mobile/src/i18n/en.ts");
const { zh } = await import("../../../src/mobile/src/i18n/zh.ts");
const { computeKeyboardInset, shouldScrollForCardGrowth } = await import("../../../src/mobile/src/ui/approvals/approvalKeyboard.ts");
const { auditName } = await import("../../../src/mobile/src/ui/computer/auditName.ts");
const { resolvePromptMaxHeight, resolvePromptMode, shouldStackPromptActions } = await import("../../../src/mobile/src/ui/notifications/permissionPromptState.ts");
const { computePinnedTrayMaxHeight, hasArrivedApproval, revealOffset } = await import("../../../src/mobile/src/ui/session/pinnedApprovals.ts");
const { resolveSessionTitle } = await import("../../../src/mobile/src/ui/session/sessionControl.ts");

async function waitFor(check, timeoutMs = 4000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

test("L-60 & L-61: lock screen prompt caps height, stacks actions at large text, and handles denied feedback", () => {
  assert.equal(resolvePromptMaxHeight({ windowHeight: 667, topInset: 20, bottomOffset: 88 }), 374);
  assert.equal(resolvePromptMaxHeight({ windowHeight: 844, topInset: 47, bottomOffset: 100 }), 473);
  assert.equal(resolvePromptMaxHeight({ windowHeight: 400, topInset: 40, bottomOffset: 120 }), 216);
  assert.equal(shouldStackPromptActions(1.0, 375), false);
  assert.equal(shouldStackPromptActions(1.0, 320), true);
  assert.equal(shouldStackPromptActions(1.5, 390), true);

  const base = { ready: true, supported: true, permission: "undetermined", enabled: false, promptDismissed: false, sawApproval: true, onboarded: true, onSupportedTab: true, deniedFeedback: false };
  assert.equal(resolvePromptMode(base), "ask");
  assert.equal(resolvePromptMode({ ...base, permission: "denied" }), "hidden");
  assert.equal(resolvePromptMode({ ...base, permission: "denied", deniedFeedback: true }), "denied");
  assert.equal(resolvePromptMode({ ...base, permission: "granted", deniedFeedback: true }), "ask");
  assert.equal(resolvePromptMode({ ...base, enabled: true, deniedFeedback: true }), "hidden");
  assert.equal(resolvePromptMode({ ...base, promptDismissed: true }), "hidden");
});

test("L-63: session title prefers live session title, falls back to route param, then fallback", () => {
  assert.equal(resolveSessionTitle("Fix sidebar", "Live title", "Session"), "Live title");
  assert.equal(resolveSessionTitle("Fix sidebar", null, "Session"), "Fix sidebar");
  assert.equal(resolveSessionTitle("", "Live title", "Session"), "Live title");
  assert.equal(resolveSessionTitle("   ", "  Live title  ", "Session"), "Live title");
  assert.equal(resolveSessionTitle(undefined, null, "Session"), "Session");
});

test("L-65: pinned approvals tray reserves message space and detects newly arrived approvals", () => {
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 600, keyboardOpen: false, expanded: false }), 0);
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 0, keyboardOpen: false, expanded: true }), 280);
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 600, keyboardOpen: false, expanded: true }), 348);
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 600, keyboardOpen: true, expanded: true }), 348);
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 360, keyboardOpen: false, expanded: true }), 140);
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 360, keyboardOpen: true, expanded: true }), 196);
  assert.equal(hasArrivedApproval(["a", "b"], ["a", "b"]), false);
  assert.equal(hasArrivedApproval(["a"], ["a", "b"]), true);
  assert.equal(hasArrivedApproval(["a", "b"], ["a"]), false);
});

test("L-66: approval keyboard inset adapts to iOS/Android overlap and detects card growth", () => {
  assert.equal(computeKeyboardInset({ keyboardHeight: 0, containerBottom: 760, windowHeight: 844, platform: "ios" }), 0);
  assert.equal(computeKeyboardInset({ keyboardHeight: 336, keyboardScreenY: 508, containerBottom: 760, windowHeight: 844, platform: "ios" }), 252);
  assert.equal(computeKeyboardInset({ keyboardHeight: 300, keyboardScreenY: 544, containerBottom: 420, windowHeight: 844, platform: "android" }), 0);
  assert.equal(computeKeyboardInset({ keyboardHeight: 290, containerBottom: 667, windowHeight: 667, platform: "android" }), 290);
  assert.equal(computeKeyboardInset({ keyboardHeight: 290, windowHeight: 667, platform: "ios" }), 290);
  assert.equal(shouldScrollForCardGrowth({ keyboardInset: 240, prevHeight: 180, nextHeight: 240 }), true);
  assert.equal(shouldScrollForCardGrowth({ keyboardInset: 240, prevHeight: 240, nextHeight: 244 }), false);
  assert.equal(shouldScrollForCardGrowth({ keyboardInset: 0, prevHeight: 180, nextHeight: 240 }), false);
  assert.equal(shouldScrollForCardGrowth({ keyboardInset: 240, prevHeight: undefined, nextHeight: 240 }), false);
});

test("L-70: audit log names never expose raw RPC method identifiers in zh or en", () => {
  const cases = [
    ["builtin:clipboard", "copyText"],
    ["builtin:clipboard", "pasteText"],
    ["builtin:clipboard", "imagePut"],
    ["builtin:clipboard", "imagePutChunk"],
    ["builtin:clipboard", "imagePutDone"],
    ["builtin:clipboard", "imagePutCancel"],
    ["builtin:clipboard", "setFavorite"],
    ["builtin:clipboard", "remove"],
    ["builtin:file-shelf", "put"],
    ["builtin:file-shelf", "putChunk"],
    ["builtin:file-shelf", "putDone"],
    ["builtin:file-shelf", "putCancel"],
    ["builtin:system", "setVolume"],
    ["builtin:system", "unknownFutureMethod"],
    ["@third/plugin", "rawRpcMethod"],
  ];
  for (const dict of [zh, en]) {
    const t = (key) => dict[key];
    for (const [plugin, method] of cases) {
      const label = auditName({ at: 1, device: "Phone", plugin, level: "write", method, outcome: "succeeded" }, t);
      assert.equal(label.includes(method), false, `auditName leaked raw method ${method} in ${label}`);
    }
  }
});

test("L-65 demo: sending a prompt on a session with pending approvals keeps needs-approval status", async () => {
  const client = createDemoClient({ lang: "zh", streamStepMs: 5 });
  const appended = [];
  client.on("transcript.appended", (data) => appended.push(data));
  await client.request("control.sendPrompt", { provider: "claudeCode", sessionId: "demo-need", text: "先说明影响范围", clientId: "need-1" });
  await waitFor(() => appended.length >= 2);
  const { sessions } = await client.request("agents.sessions");
  const need = sessions.find((item) => item.sessionId === "demo-need");
  assert.equal(need?.light, "needs");
  assert.equal(need?.phase, "waiting");
  assert.equal(need?.pendingApprovals, 2);
  client.close();
});

test("L-72, L-73 & L-74: TransferHub and ResumeLog isolate demo state and singular/demo copy matches", async () => {
  let scope = "desk-real";
  const scopeListeners = new Set();
  const forgetListeners = new Set();
  const calls = [];
  const demoClient = createDemoClient({ lang: "en", streamStepMs: 5 });
  const hub = new TransferHub({
    currentScope: () => scope,
    subscribeScope: (fn) => (scopeListeners.add(fn), () => scopeListeners.delete(fn)),
    onForget: (fn) => (forgetListeners.add(fn), () => forgetListeners.delete(fn)),
    callFor: (id) => (method, params) => {
      calls.push({ id, method });
      if (id === DEMO_DESKTOP_ID) return demoClient.request("surfaces.call", { ...BUILTINS.files, method, params });
      if (method === "fetch") return Promise.resolve({ transfer: "real-tx", name: "real.txt", bytes: 4, chunkBytes: 4, chunks: 1, paceMs: 0 });
      if (method === "fetchChunk") return Promise.resolve({ data: "YWJjZA" });
      return Promise.resolve({ ok: true });
    },
    open: async (name) => ({ write: async () => undefined, finish: async () => `file://${name}`, abort: () => undefined }),
  });

  hub.fetch("real-1", "real.txt", 4);
  await waitFor(() => hub.snapshot().length === 1 && hub.snapshot()[0].state === "done");
  assert.equal(hub.snapshot()[0].name, "real.txt");

  scope = DEMO_DESKTOP_ID;
  for (const fn of scopeListeners) fn();
  assert.deepEqual(hub.snapshot(), []);
  hub.fetch("demo-f1", "release-notes-draft.md", 153);
  await waitFor(() => hub.snapshot().length === 1 && hub.snapshot()[0].state === "done");
  hub.clearFinished();
  assert.deepEqual(hub.snapshot(), []);
  hub.fetch("demo-f1", "release-notes-draft.md", 153);
  await waitFor(() => hub.snapshot().length === 1 && hub.snapshot()[0].state === "done");

  scope = "desk-real";
  for (const fn of scopeListeners) fn();
  for (const fn of forgetListeners) fn(DEMO_DESKTOP_ID);
  assert.equal(hub.snapshot().length, 1);
  assert.equal(hub.snapshot()[0].name, "real.txt");

  scope = DEMO_DESKTOP_ID;
  for (const fn of scopeListeners) fn();
  assert.deepEqual(hub.snapshot(), []);
  assert.equal(calls.some((entry) => entry.id === "desk-real" && entry.method === "demo-f1"), false);
  demoClient.close();

  const log = new ResumeLog();
  log.start(2000, true);
  log.finish("lan", true);
  assert.equal(log.snapshot().length, 1);
  const realAt = log.snapshot()[0].at;
  log.enterDemo(1_700_000_000_000);
  assert.equal(log.snapshot().length, 3);
  assert.equal(log.snapshot().some((sample) => sample.at === realAt), false);
  log.clear();
  assert.equal(log.snapshot().length, 0);
  log.exitDemo();
  assert.equal(log.snapshot().length, 1);
  assert.equal(log.snapshot()[0].at, realAt);

  assert.equal(en.clipHiddenOne, "1 sensitive item not synced");
  assert.equal(zh.demoGotIt, "知道了");
  assert.equal(en.demoGotIt, "Got it");
});

test("writing a note in the tray takes the whole body and shows the bottom of that card", () => {
  assert.equal(computePinnedTrayMaxHeight({ bodyHeight: 260, keyboardOpen: true, expanded: true, editing: true }), 216);
  assert.ok(computePinnedTrayMaxHeight({ bodyHeight: 260, keyboardOpen: true, expanded: true }) < 216);
  assert.equal(revealOffset({ y: 340, height: 420 }, 216), 544);
  assert.equal(revealOffset({ y: 8, height: 150 }, 216), 0);
});
