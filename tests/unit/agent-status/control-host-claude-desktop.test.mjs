import assert from "node:assert/strict";
import { test } from "node:test";
import { createControlAdapterRegistry, provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

function desktopProbe(overrides = {}) {
  return {
    provider: "claudeCode",
    sessionId: "cli-1",
    controlTier: "L3",
    canReadHistory: true,
    canApprove: true,
    canSendPrompt: false,
    canSwitchEffort: false,
    canInterrupt: false,
    needsUnlock: true,
    running: true,
    hostApp: "Claude",
    desktopApp: "claude",
    screenLocked: false,
    ...overrides,
  };
}

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const BRIDGE = { plugin: "@fuyu/mobile-bridge" };

function plugin(id, source, { permissions = [], restricted = false, official = false } = {}) {
  return { options: { id, [SOURCE]: { source, official, declared: { permissions } }, ...(restricted ? { [TIER]: "restricted" } : {}) } };
}

const PLUGINS = [
  plugin("@fuyu/mobile-bridge", "market", { permissions: ["computer:control"], official: true }),
  plugin("granted-tool", "market", { permissions: ["computer:control"] }),
  plugin("ungranted-tool", "market", { permissions: ["computer:control"] }),
  plugin("undeclared-tool", "market"),
  plugin("hand-installed", "manual", { permissions: ["computer:control"], restricted: true }),
];
const GRANTED = new Set(["granted-tool", "hand-installed", "undeclared-tool"]);

function harness(probe, sendDesktop = () => ({ accepted: true, tierUsed: "L2", mode: "claude-desktop" })) {
  const calls = [];
  let impl = null;
  const ctx = {
    loader: { list: [...PLUGINS], entries() { return this.list; } },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        if (method === "agents.control.probe") return { ...probe, provider: params.provider, sessionId: params.sessionId };
        if (method === "agents.control.sendDesktop") return sendDesktop(params);
        if (method === "systemControl.grantStatus") return { computer: GRANTED.has(params.pluginId) };
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), { emit: () => undefined }) },
    provide: () => undefined,
    effect: () => undefined,
  };
  provideControlService(ctx, createControlAdapterRegistry());
  return { impl, ctx, calls, sent: () => calls.filter((call) => call.method === "agents.control.sendDesktop") };
}

test("a Claude desktop session is offered as L2 and says it brings Claude to the front", async () => {
  const { impl } = harness(desktopProbe());
  const caps = await impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE);
  assert.equal(caps.controlTier, "L2");
  assert.equal(caps.canSendPrompt, true);
  assert.equal(caps.bringsToFront, true);
  assert.equal(caps.needsUnlock, false);
  assert.equal(caps.canSwitchEffort, false);
  assert.equal(caps.adapterId, "fuyu.claude-desktop");
});

test("a locked screen is reported, and sessions not in the desktop app stay L3", async () => {
  const locked = await harness(desktopProbe({ screenLocked: true })).impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE);
  assert.equal(locked.needsUnlock, true);
  assert.equal(locked.reasonCode, "SCREEN_LOCKED");
  const noAx = await harness(desktopProbe({ reasonCode: "NO_ACCESSIBILITY" })).impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE);
  assert.equal(noAx.controlTier, "L3");
  assert.equal(noAx.canSendPrompt, false);
  assert.equal(noAx.reasonCode, "NO_ACCESSIBILITY");
  const terminal = await harness(desktopProbe({ desktopApp: undefined, reasonCode: "NEEDS_IDE_EXTENSION" })).impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE);
  assert.equal(terminal.controlTier, "L3");
  assert.equal(terminal.canSendPrompt, false);
  assert.equal(terminal.bringsToFront, undefined);
  assert.equal(terminal.reasonCode, "NEEDS_IDE_EXTENSION");
  const codex = await harness(desktopProbe({ provider: "codex", reasonCode: "UNSUPPORTED" })).impl.capabilities({ provider: "codex", sessionId: "cli-1" }, BRIDGE);
  assert.equal(codex.controlTier, "L3");
  assert.equal(codex.reasonCode, "UNSUPPORTED");
});

test("nothing is typed into Claude unless the request allows bringing it to the front", async () => {
  const h = harness(desktopProbe());
  const refused = await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "hi" }, BRIDGE);
  assert.equal(refused.accepted, false);
  assert.equal(refused.errorCode, "FOREGROUND_NOT_ALLOWED");
  assert.equal(h.sent().length, 0);

  const sent = await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "hi", effort: "high", allowForegroundFallback: true }, BRIDGE);
  assert.deepEqual(sent, { accepted: true, tierUsed: "L2", mode: "claude-desktop" });
  assert.deepEqual(h.sent().map((call) => call.params), [{ provider: "claudeCode", sessionId: "cli-1", text: "hi" }]);
});

test("a refusal from the desktop side reaches the phone with its code", async () => {
  const h = harness(desktopProbe(), () => ({ accepted: false, tierUsed: null, errorCode: "INPUT_NOT_EMPTY", message: "draft" }));
  const answer = await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "hi", allowForegroundFallback: true }, BRIDGE);
  assert.deepEqual(answer, { accepted: false, tierUsed: null, errorCode: "INPUT_NOT_EMPTY", message: "draft" });
});

test("only the phone remote or a plugin granted computer control can type into Claude, whatever it sends", async () => {
  const send = { provider: "claudeCode", sessionId: "cli-1", text: "hi", allowForegroundFallback: true };
  for (const caller of [
    { plugin: "ungranted-tool" },
    { plugin: "undeclared-tool" },
    { plugin: "hand-installed" },
    { plugin: "not-loaded" },
    { plugin: "@fuyu/mobile-bridge", window: "settings" },
    { plugin: "granted-tool", window: "peer" },
    { window: "island" },
    undefined,
  ]) {
    const h = harness(desktopProbe());
    const answer = await h.impl.sendPrompt(send, caller);
    assert.equal(answer.accepted, false, JSON.stringify(caller));
    assert.equal(answer.errorCode, "DESKTOP_CONTROL_NOT_GRANTED", JSON.stringify(caller));
    assert.equal(h.sent().length, 0, JSON.stringify(caller));
    const caps = await h.impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, caller);
    assert.equal(caps.canSendPrompt, false, JSON.stringify(caller));
    assert.equal(caps.bringsToFront, undefined, JSON.stringify(caller));
    assert.equal(caps.reasonCode, "DESKTOP_CONTROL_NOT_GRANTED", JSON.stringify(caller));
  }
  const granted = harness(desktopProbe());
  assert.equal((await granted.impl.sendPrompt(send, { plugin: "granted-tool" })).accepted, true);
  assert.equal(granted.sent().length, 1);
});

test("a phone remote installed by hand is not trusted to type into Claude", async () => {
  const h = harness(desktopProbe());
  h.ctx.loader.list[0] = plugin("@fuyu/mobile-bridge", "manual");
  const answer = await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "hi", allowForegroundFallback: true }, BRIDGE);
  assert.equal(answer.errorCode, "DESKTOP_CONTROL_NOT_GRANTED");
  assert.equal(h.sent().length, 0);
});
