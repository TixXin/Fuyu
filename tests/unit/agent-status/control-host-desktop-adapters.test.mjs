import assert from "node:assert/strict";
import { test } from "node:test";
import { createControlAdapterRegistry, provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const PLUGINS = [
  { options: { id: "@fuyu/mobile-bridge", [SOURCE]: { source: "market", declared: { permissions: [] } } } },
  { options: { id: "nosy-tool", [SOURCE]: { source: "market", declared: { permissions: ["computer:control"] } } } },
];
const BRIDGE = { plugin: "@fuyu/mobile-bridge" };

function harness(probe) {
  const calls = [];
  let impl = null;
  const ctx = {
    loader: { entries: () => PLUGINS },
    rust: {
      call: async (method, params) => {
        calls.push(method);
        if (method === "agents.control.probe") return { canReadHistory: true, canApprove: false, canSendPrompt: false, canSwitchEffort: false, needsUnlock: false, running: true, screenLocked: false, controlTier: "L3", ...probe, provider: params.provider, sessionId: params.sessionId };
        if (method === "systemControl.grantStatus") return { computer: false };
        if (method.startsWith("agents.control.send")) return { accepted: true, tierUsed: "L2", mode: method };
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), { emit: () => undefined }) },
    provide: () => undefined,
    effect: () => undefined,
  };
  provideControlService(ctx, createControlAdapterRegistry());
  return { impl, sends: () => calls.filter((method) => method.startsWith("agents.control.send")) };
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
    [createTerminalAdapter(never), { provider: "codex", desktopApp: "terminal" }],
    [createAntigravityDesktopAdapter(never), { provider: "antigravity", desktopApp: "antigravity" }],
  ]) {
    assert.equal(await adapter.match({ ...session, reasonCode: "NO_ACCESSIBILITY" }), false, adapter.id);
    assert.deepEqual(await adapter.match({ ...session, screenLocked: true }), { matched: true, needsUnlock: true, bringsToFront: true, reasonCode: "SCREEN_LOCKED" }, adapter.id);
    assert.deepEqual(await adapter.match(session), { matched: true, needsUnlock: false, bringsToFront: true }, adapter.id);
  }
});
