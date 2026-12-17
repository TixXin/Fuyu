import assert from "node:assert/strict";
import { test } from "node:test";
import { createClaudeDesktopAdapter, matchBuiltinAdapter } from "../../../src/desktop/ui/features/agent-status/host/claudeDesktopAdapter.mjs";
import { createTerminalAdapter, TERMINAL_ADAPTER_ID } from "../../../src/desktop/ui/features/agent-status/host/terminalAdapter.mjs";

function terminalSession(overrides = {}) {
  return {
    provider: "codex",
    sessionId: "sess-1",
    cwd: "/tmp/repo",
    title: "Fix tests",
    hostApp: "Terminal",
    running: true,
    desktopApp: "terminal",
    screenLocked: false,
    ...overrides,
  };
}

test("terminal adapter matches any provider with desktopApp=terminal and reports bringsToFront and screen lock", async () => {
  const adapter = createTerminalAdapter(async () => {
    throw new Error("should not call rust during match");
  });
  assert.equal(adapter.id, TERMINAL_ADAPTER_ID);
  assert.equal(adapter.provider, "*");

  for (const provider of ["claudeCode", "codex", "antigravity", "opencode"]) {
    const queues = provider === "claudeCode" || provider === "codex";
    assert.deepEqual(adapter.match(terminalSession({ provider })), {
      matched: true,
      needsUnlock: false,
      bringsToFront: true,
      ...(queues ? { canSteer: true } : {}),
    });
  }
  assert.deepEqual(adapter.match(terminalSession({ screenLocked: true })), {
    matched: true,
    needsUnlock: true,
    bringsToFront: true,
    canSteer: true,
    reasonCode: "SCREEN_LOCKED",
  });
  assert.equal(adapter.match(terminalSession({ desktopApp: "claude" })), false);
  assert.equal(adapter.match(terminalSession({ desktopApp: null })), false);
  assert.equal(adapter.match(terminalSession({ desktopApp: undefined })), false);

  const matched = await matchBuiltinAdapter([createClaudeDesktopAdapter(async () => ({})), adapter], terminalSession({ provider: "antigravity" }));
  assert.equal(matched?.adapter.id, "fuyu.terminal");
  assert.equal(matched?.bringsToFront, true);
  assert.equal(matched?.needsUnlock, false);
});

test("terminal adapter refuses without allowForegroundFallback and never calls Rust", async () => {
  const calls = [];
  const adapter = createTerminalAdapter(async (method, params) => {
    calls.push({ method, params });
    return { accepted: true, tierUsed: "L2", mode: "terminal" };
  });

  const refused = await adapter.sendPrompt({
    ...terminalSession(),
    text: "run tests",
    effort: null,
    model: null,
    allowForegroundFallback: false,
  });
  assert.equal(refused.accepted, false);
  assert.equal(refused.errorCode, "FOREGROUND_NOT_ALLOWED");
  assert.equal(calls.length, 0);

  const sent = await adapter.sendPrompt({
    ...terminalSession({ provider: "opencode", sessionId: "oc-9" }),
    text: "run tests",
    effort: "high",
    model: "m",
    allowForegroundFallback: true,
  });
  assert.deepEqual(sent, { accepted: true, mode: "terminal" });
  assert.deepEqual(calls, [
    {
      method: "agents.control.sendTerminal",
      params: { provider: "opencode", sessionId: "oc-9", text: "run tests" },
    },
  ]);
});

test("terminal adapter passes Rust refusal codes and messages straight through", async () => {
  for (const payload of [
    { accepted: false, tierUsed: null, errorCode: "BAD_TEXT", message: "control characters" },
    { accepted: false, tierUsed: null, errorCode: "WRONG_SESSION", message: "different tab" },
    { accepted: false, tierUsed: null, errorCode: "FOCUS_LOST", message: "lost focus" },
  ]) {
    const adapter = createTerminalAdapter(async () => payload);
    const outcome = await adapter.sendPrompt({
      ...terminalSession(),
      text: "hi",
      effort: null,
      model: null,
      allowForegroundFallback: true,
    });
    assert.deepEqual(outcome, {
      accepted: false,
      errorCode: payload.errorCode,
      message: payload.message,
    });
  }
});
