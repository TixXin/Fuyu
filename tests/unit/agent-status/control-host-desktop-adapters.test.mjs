import assert from "node:assert/strict";
import { test } from "node:test";
import { createControlAdapterRegistry, provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const PLUGINS = [
  { options: { id: "@fuyu/mobile-bridge", [SOURCE]: { source: "market", official: true, declared: { permissions: [] } } } },
  { options: { id: "nosy-tool", [SOURCE]: { source: "market", declared: { permissions: ["computer:control"] } } } },
];
const BRIDGE = { plugin: "@fuyu/mobile-bridge" };

function harness(probe) {
  const calls = [];
  const sentParams = [];
  let impl = null;
  const ctx = {
    loader: { entries: () => PLUGINS },
    rust: {
      call: async (method, params) => {
        calls.push(method);
        if (method === "agents.control.probe") return { canReadHistory: true, canApprove: false, canSendPrompt: false, canSwitchEffort: false, needsUnlock: false, running: true, screenLocked: false, controlTier: "L3", ...probe, provider: params.provider, sessionId: params.sessionId };
        if (method === "systemControl.grantStatus") return { computer: false };
        if (method.startsWith("agents.control.send")) {
          sentParams.push(params);
          return { accepted: true, tierUsed: "L2", mode: method };
        }
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), { emit: () => undefined }) },
    provide: () => undefined,
    effect: () => undefined,
  };
  provideControlService(ctx, createControlAdapterRegistry());
  return { impl, sentParams, sends: () => calls.filter((method) => method.startsWith("agents.control.send")) };
}

for (const [label, provider, desktopApp, method, adapterId] of [
  ["a terminal session", "codex", "terminal", "agents.control.sendTerminal", "fuyu.terminal"],
  ["an Antigravity desktop session", "antigravity", "antigravity", "agents.control.sendAntigravity", "fuyu.antigravity-desktop"],
]) {
  test(`${label} replies through its own adapter, only for the phone remote`, async () => {
    const h = harness({ desktopApp });
    const caps = await h.impl.capabilities({ provider, sessionId: "s-1" }, BRIDGE);
    assert.equal(caps.controlTier, "L2");
    assert.equal(caps.adapterId, adapterId);
    assert.equal(caps.bringsToFront, true);
    const send = { provider, sessionId: "s-1", text: "hi", allowForegroundFallback: true };
    const refused = await h.impl.sendPrompt(send, { plugin: "nosy-tool" });
    assert.equal(refused.errorCode, "DESKTOP_CONTROL_NOT_GRANTED");
    assert.deepEqual(h.sends(), []);
    const sent = await h.impl.sendPrompt(send, BRIDGE);
    assert.equal(sent.accepted, true);
    assert.deepEqual(h.sends(), [method]);
  });
}

test("terminal and Antigravity adapters step aside without Accessibility and report a locked screen", async () => {
  const { createTerminalAdapter } = await import("../../../src/desktop/ui/features/agent-status/host/terminalAdapter.mjs");
  const { createAntigravityDesktopAdapter } = await import("../../../src/desktop/ui/features/agent-status/host/antigravityDesktopAdapter.mjs");
  const never = async () => assert.fail("Rust must not be called");
  for (const [adapter, session] of [
    [createTerminalAdapter(never), { provider: "opencode", desktopApp: "terminal" }],
    [createAntigravityDesktopAdapter(never), { provider: "antigravity", desktopApp: "antigravity" }],
  ]) {
    assert.equal(await adapter.match({ ...session, reasonCode: "NO_ACCESSIBILITY" }), false, adapter.id);
    assert.deepEqual(await adapter.match({ ...session, screenLocked: true }), { matched: true, needsUnlock: true, bringsToFront: true, reasonCode: "SCREEN_LOCKED" }, adapter.id);
    assert.deepEqual(await adapter.match(session), { matched: true, needsUnlock: false, bringsToFront: true }, adapter.id);
  }

  const terminal = createTerminalAdapter(never);
  assert.equal(await terminal.match({ provider: "codex", desktopApp: "terminal", reasonCode: "NO_AUTOMATION" }), false);

  const noAuto = harness({ desktopApp: "terminal", reasonCode: "NO_AUTOMATION" });
  const caps = await noAuto.impl.capabilities({ provider: "codex", sessionId: "s-1" }, BRIDGE);
  assert.equal(caps.controlTier, "L3");
  assert.equal(caps.canSendPrompt, false);
  assert.equal(caps.reasonCode, "NO_AUTOMATION");
  const send = await noAuto.impl.sendPrompt({ provider: "codex", sessionId: "s-1", text: "hi", allowForegroundFallback: true }, BRIDGE);
  assert.equal(send.accepted, false);
  assert.equal(send.errorCode, "NO_AUTOMATION");
  assert.deepEqual(noAuto.sends(), []);
});

test("talking to a busy agent is offered only where its own queue takes it, and steer reaches Rust", async () => {
  const offered = async (provider, probe) => (await harness(probe).impl.capabilities({ provider, sessionId: "s-1" }, BRIDGE)).canSteer;
  assert.equal(await offered("claudeCode", { desktopApp: "claude" }), true);
  assert.equal(await offered("codex", { desktopApp: "terminal" }), true);
  assert.equal(await offered("antigravity", { desktopApp: "terminal" }), undefined);
  assert.equal(await offered("antigravity", { desktopApp: "antigravity" }), undefined);
  assert.equal(await offered("claudeCode", { controlTier: "L1", canSendPrompt: true, channel: "tmux" }), true);
  assert.equal(await offered("opencode", { controlTier: "L1", canSendPrompt: true, channel: "tmux" }), undefined);
  assert.equal(await offered("claudeCode", { controlTier: "L1", canSendPrompt: true, channel: "claude-cli" }), undefined);

  const h = harness({ desktopApp: "claude" });
  await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "s-1", text: "hi", allowForegroundFallback: true, steer: true }, BRIDGE);
  await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "s-1", text: "hi", allowForegroundFallback: true }, BRIDGE);
  assert.deepEqual(h.sentParams.map((params) => params.steer), [true, undefined]);
  await assert.rejects(h.impl.sendPrompt({ provider: "claudeCode", sessionId: "s-1", text: "hi", steer: "yes" }, BRIDGE), /steer must be a boolean/);
});
