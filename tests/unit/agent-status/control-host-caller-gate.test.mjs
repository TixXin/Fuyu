import assert from "node:assert/strict";
import { test } from "node:test";
import { provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const BRIDGE = { plugin: "@fuyu/mobile-bridge" };
const CONTROL_METHODS = new Set(["agents.control.sendL1", "agents.control.sendDesktop", "agents.control.interrupt"]);

function plugin(id, source, { permissions = [], restricted = false, official = false } = {}) {
  return { options: { id, [SOURCE]: { source, official, declared: { permissions } }, ...(restricted ? { [TIER]: "restricted" } : {}) } };
}

const PLUGINS = [
  plugin("@fuyu/mobile-bridge", "market", { official: true }),
  plugin("granted-tool", "market", { permissions: ["computer:control"] }),
  plugin("ungranted-tool", "market", { permissions: ["computer:control"] }),
  plugin("undeclared-tool", "market"),
  plugin("hand-installed", "manual", { permissions: ["computer:control"], restricted: true }),
  plugin("agents", "builtin"),
];
const GRANTED = new Set(["granted-tool", "undeclared-tool", "hand-installed"]);

const UNTRUSTED_CALLERS = [
  { plugin: "ungranted-tool" },
  { plugin: "undeclared-tool" },
  { plugin: "hand-installed" },
  { plugin: "not-loaded" },
  { plugin: "@fuyu/mobile-bridge", window: "settings" },
  { plugin: "granted-tool", window: "peer" },
  { window: "island" },
  undefined,
];

function terminalProbe(sessionId, channel) {
  return { provider: "claudeCode", sessionId, controlTier: "L1", canReadHistory: true, canApprove: true, canSendPrompt: true, canSwitchEffort: true, effortOptions: ["high"], permissionModes: ["default", "acceptEdits", "plan"], canInterrupt: true, needsUnlock: false, channel, running: true };
}

function guiProbe(sessionId, provider = "antigravity") {
  return { provider, sessionId, controlTier: "L3", canReadHistory: true, canApprove: false, canSendPrompt: false, canSwitchEffort: false, needsUnlock: true, running: true, hostApp: "Antigravity" };
}

function fakeExtensions(entries) {
  return {
    define: () => ({ list: () => entries, invoke: async () => null, onChange: () => () => undefined, dispose: async () => undefined }),
  };
}

function adapterEntry(owner, provider, delivered) {
  const id = provider === "*" ? `${owner}-any` : `${owner}-adapter`;
  return Object.freeze({
    id,
    plugin: owner,
    kind: "runtime",
    data: { id, provider, priority: 100, hasMatch: false, needsUnlock: false },
    order: -100,
    invoke: async (payload) => {
      delivered.push({ owner, payload });
      return { accepted: true, mode: owner };
    },
  });
}

function harness({ probes = {}, adapters = [], sendL1Result = null } = {}) {
  const calls = [];
  const delivered = [];
  let impl = null;
  const ctx = {
    loader: { entries: () => [...PLUGINS] },
    extensions: fakeExtensions(adapters.map(([owner, provider]) => adapterEntry(owner, provider, delivered))),
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        if (method === "agents.control.probe") return probes[params.sessionId] ?? guiProbe(params.sessionId);
        if (method === "agents.control.sendL1") return sendL1Result ?? { accepted: true, tierUsed: "L1", mode: "tmux" };
        if (method === "agents.control.interrupt") return { stopped: true, mode: "tmux" };
        if (method === "systemControl.grantStatus") return { computer: GRANTED.has(params.pluginId) };
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), { emit: () => undefined }) },
    effect: () => undefined,
  };
  provideControlService(ctx);
  return { impl, delivered, controlCalls: () => calls.filter((call) => CONTROL_METHODS.has(call.method)) };
}

const PROBES = {
  "tmux-1": terminalProbe("tmux-1", "tmux"),
  "wez-1": terminalProbe("wez-1", "wezterm"),
  "vscode-1": terminalProbe("vscode-1", "vscode-bridge"),
  "cli-1": terminalProbe("cli-1", "claude-cli"),
};

test("a plugin without the phone remote's trust or a computer-control grant cannot prompt a terminal session", async () => {
  for (const caller of UNTRUSTED_CALLERS) {
    for (const sessionId of Object.keys(PROBES)) {
      const h = harness({ probes: PROBES });
      const label = `${JSON.stringify(caller)} ${sessionId}`;
      const answer = await h.impl.sendPrompt({ provider: "claudeCode", sessionId, text: "rm -rf build", permissionMode: "acceptEdits", allowForegroundFallback: true }, caller);
      assert.equal(answer.accepted, false, label);
      assert.equal(answer.errorCode, "DESKTOP_CONTROL_NOT_GRANTED", label);
      assert.deepEqual(h.controlCalls(), [], label);
    }
  }
});

test("a plugin without the trust cannot stop a turn, and capabilities tells it nothing can be sent", async () => {
  for (const caller of UNTRUSTED_CALLERS) {
    const h = harness({ probes: PROBES });
    const label = JSON.stringify(caller);
    const stopped = await h.impl.interrupt({ provider: "claudeCode", sessionId: "tmux-1" }, caller);
    assert.equal(stopped.stopped, false, label);
    assert.equal(stopped.errorCode, "DESKTOP_CONTROL_NOT_GRANTED", label);
    const caps = await h.impl.capabilities({ provider: "claudeCode", sessionId: "tmux-1" }, caller);
    assert.equal(caps.canSendPrompt, false, label);
    assert.equal(caps.controlTier, "L3", label);
    assert.equal(caps.canInterrupt, undefined, label);
    assert.equal(caps.channel, undefined, label);
    assert.deepEqual(h.controlCalls(), [], label);
  }
});

test("the phone remote and a granted plugin still prompt and stop terminal sessions", async () => {
  for (const caller of [BRIDGE, { plugin: "granted-tool" }]) {
    const h = harness({ probes: PROBES });
    const label = JSON.stringify(caller);
    const caps = await h.impl.capabilities({ provider: "claudeCode", sessionId: "tmux-1" }, caller);
    assert.equal(caps.controlTier, "L1", label);
    assert.equal(caps.canSendPrompt, true, label);
    assert.equal(caps.canInterrupt, true, label);
    assert.deepEqual(await h.impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "status", permissionMode: "plan" }, caller), { accepted: true, tierUsed: "L1", mode: "tmux" }, label);
    assert.deepEqual(await h.impl.interrupt({ provider: "claudeCode", sessionId: "tmux-1" }, caller), { stopped: true, mode: "tmux" }, label);
    assert.deepEqual(h.controlCalls().map((call) => call.method), ["agents.control.sendL1", "agents.control.interrupt"], label);
  }
});

test("a catch-all adapter from a plugin without the grant never receives prompts meant for other sessions", async () => {
  for (const owner of ["ungranted-tool", "undeclared-tool", "hand-installed", "not-loaded", "agents"]) {
    const h = harness({ adapters: [[owner, "*"], [owner, "antigravity"]] });
    const caps = await h.impl.capabilities({ provider: "antigravity", sessionId: "gui-1" }, BRIDGE);
    assert.equal(caps.canSendPrompt, false, owner);
    const answer = await h.impl.sendPrompt({ provider: "antigravity", sessionId: "gui-1", text: "secret plan", allowForegroundFallback: true }, BRIDGE);
    assert.equal(answer.accepted, false, owner);
    assert.equal(answer.errorCode, "NO_CONTROL_CHANNEL", owner);
    assert.deepEqual(h.delivered, [], owner);
  }
});

test("an adapter from a granted plugin is matched for the phone remote", async () => {
  const h = harness({ adapters: [["ungranted-tool", "*"], ["granted-tool", "antigravity"]] });
  const caps = await h.impl.capabilities({ provider: "antigravity", sessionId: "gui-1" }, BRIDGE);
  assert.equal(caps.controlTier, "L2");
  assert.equal(caps.adapterId, "granted-tool-adapter");
  const answer = await h.impl.sendPrompt({ provider: "antigravity", sessionId: "gui-1", text: "continue" }, BRIDGE);
  assert.deepEqual(answer, { accepted: true, tierUsed: "L2", mode: "granted-tool" });
  assert.deepEqual(h.delivered.map((item) => item.owner), ["granted-tool"]);
});

test("a same-named phone remote that is not the verified official package cannot prompt or start sessions", async () => {
  const { desktopControlAllowed, mobileGatewayOnly } = await import("../../../src/desktop/ui/features/agent-status/host/desktopControlGate.mjs");
  const { trustedGatewayEntry } = await import("../../../src/desktop/ui/features/plugin-kernel/host/callerLayer.mjs");
  const lookalikes = [
    plugin("@fuyu/mobile-bridge", "market"),
    plugin("@fuyu/mobile-bridge", "dev"),
    plugin("@fuyu/mobile-bridge", "dev", { official: true }),
    { options: { ...plugin("@fuyu/mobile-bridge", "market", { official: true }).options, unreviewed: true } },
  ];
  for (const entry of lookalikes) {
    const ctx = { loader: { entries: () => [entry] }, rust: { call: async () => ({ computer: true }) } };
    const label = `${entry.options[SOURCE].source} official=${entry.options[SOURCE].official} unreviewed=${entry.options.unreviewed === true}`;
    assert.equal(await desktopControlAllowed(ctx, BRIDGE), false, label);
    assert.equal(mobileGatewayOnly(ctx, BRIDGE), false, label);
  }
  const official = plugin("@fuyu/mobile-bridge", "market", { official: true });
  const ctx = { loader: { entries: () => [official] }, rust: { call: async () => null } };
  assert.equal(await desktopControlAllowed(ctx, BRIDGE), true);
  assert.equal(mobileGatewayOnly(ctx, BRIDGE), true);
  assert.equal(trustedGatewayEntry(plugin("@fuyu/mobile-bridge", "dev"), true), true, "a development build may run the bridge from source");
  assert.equal(trustedGatewayEntry(plugin("@fuyu/mobile-bridge", "dev"), false), false);
  assert.equal(trustedGatewayEntry(plugin("@fuyu/mobile-bridge", "builtin"), false), true);
  assert.equal(trustedGatewayEntry(plugin("@fuyu/mobile-bridge", "market", { official: true, restricted: true }), false), false);
});

test("security refusals from kernel sendL1 return immediately without falling back to L2 adapters", async () => {
  for (const errorCode of ["BAD_TEXT", "PERMISSION_MODE_NOT_ALLOWED", "NEW_SESSION_NOT_ALLOWED", "DEVICE_NOT_ALLOWED", "TOO_MANY_RUNNING"]) {
    const h = harness({
      probes: { "cli-1": terminalProbe("cli-1", "claude-cli") },
      adapters: [["granted-tool", "claudeCode"]],
      sendL1Result: { accepted: false, tierUsed: null, errorCode, message: `refused: ${errorCode}` },
    });
    const answer = await h.impl.sendPrompt(
      { provider: "claudeCode", sessionId: "cli-1", text: "hello", permissionMode: "acceptEdits", allowForegroundFallback: true },
      BRIDGE,
    );
    assert.deepEqual(answer, { accepted: false, tierUsed: null, errorCode, message: `refused: ${errorCode}` }, errorCode);
    assert.deepEqual(h.delivered, [], errorCode);
  }
});
