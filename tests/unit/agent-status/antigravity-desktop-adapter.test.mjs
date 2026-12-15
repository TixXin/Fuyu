import assert from "node:assert/strict";
import { test } from "node:test";
import { createClaudeDesktopAdapter, matchBuiltinAdapter } from "../../../src/desktop/ui/features/agent-status/host/claudeDesktopAdapter.mjs";
import {
  ANTIGRAVITY_DESKTOP_ADAPTER_ID,
  createAntigravityDesktopAdapter,
} from "../../../src/desktop/ui/features/agent-status/host/antigravityDesktopAdapter.mjs";
import { createTerminalAdapter } from "../../../src/desktop/ui/features/agent-status/host/terminalAdapter.mjs";

function antigravitySession(overrides = {}) {
  return {
    provider: "antigravity",
    sessionId: "48d17611-4c81-4c5d-bbc9-10517e4400e8",
    cwd: "/tmp/repo",
    title: "Refactor adapter",
    hostApp: "Antigravity",
    running: false,
    desktopApp: "antigravity",
    screenLocked: false,
    ...overrides,
  };
}

test("antigravity desktop adapter matches only provider=antigravity with desktopApp=antigravity", async () => {
  const adapter = createAntigravityDesktopAdapter(async () => {
    throw new Error("should not call rust during match");
  });
  assert.equal(adapter.id, ANTIGRAVITY_DESKTOP_ADAPTER_ID);
  assert.equal(adapter.provider, "antigravity");

  assert.deepEqual(adapter.match(antigravitySession()), {
    matched: true,
    needsUnlock: false,
    bringsToFront: true,
  });
  assert.deepEqual(adapter.match(antigravitySession({ screenLocked: true })), {
    matched: true,
    needsUnlock: true,
    bringsToFront: true,
    reasonCode: "SCREEN_LOCKED",
  });
  assert.equal(adapter.match(antigravitySession({ provider: "claudeCode" })), false);
  assert.equal(adapter.match(antigravitySession({ desktopApp: "terminal" })), false);
  assert.equal(adapter.match(antigravitySession({ desktopApp: "claude" })), false);
  assert.equal(adapter.match(antigravitySession({ desktopApp: null })), false);
  assert.equal(adapter.match(antigravitySession({ desktopApp: undefined })), false);

  const adapters = [
    createClaudeDesktopAdapter(async () => ({})),
    adapter,
    createTerminalAdapter(async () => ({})),
  ];
  const matched = await matchBuiltinAdapter(adapters, antigravitySession());
  assert.equal(matched?.adapter.id, "fuyu.antigravity-desktop");
  assert.equal(matched?.bringsToFront, true);
  assert.equal(matched?.needsUnlock, false);

  const cliTerminal = await matchBuiltinAdapter(adapters, antigravitySession({ desktopApp: "terminal" }));
  assert.equal(cliTerminal?.adapter.id, "fuyu.terminal");
});

test("antigravity desktop adapter refuses without allowForegroundFallback and never calls Rust", async () => {
  const calls = [];
  const adapter = createAntigravityDesktopAdapter(async (method, params) => {
    calls.push({ method, params });
    return { accepted: true, tierUsed: "L2", mode: "antigravity-desktop" };
  });

  const refused = await adapter.sendPrompt({
    ...antigravitySession(),
    text: "run tests",
    effort: null,
    model: null,
    allowForegroundFallback: false,
  });
  assert.equal(refused.accepted, false);
  assert.equal(refused.errorCode, "FOREGROUND_NOT_ALLOWED");
  assert.equal(calls.length, 0);

  const sent = await adapter.sendPrompt({
    ...antigravitySession({ sessionId: "conv-99" }),
    text: "run tests",
    effort: "high",
    model: "m",
    allowForegroundFallback: true,
  });
  assert.deepEqual(sent, { accepted: true, mode: "antigravity-desktop" });
  assert.deepEqual(calls, [
    {
      method: "agents.control.sendAntigravity",
      params: { provider: "antigravity", sessionId: "conv-99", text: "run tests" },
    },
  ]);
});

test("antigravity desktop adapter passes Rust refusal codes and messages straight through", async () => {
  for (const payload of [
    { accepted: false, tierUsed: null, errorCode: "INPUT_NOT_EMPTY", message: "draft" },
    { accepted: false, tierUsed: null, errorCode: "WRONG_SESSION", message: "different conversation" },
    { accepted: false, tierUsed: null, errorCode: "FOCUS_LOST", message: "lost focus" },
  ]) {
    const adapter = createAntigravityDesktopAdapter(async () => payload);
    const outcome = await adapter.sendPrompt({
      ...antigravitySession(),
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
