import assert from "node:assert/strict";
import { test } from "node:test";
import { agentsControlV1 } from "@fuyu/plugin-services";
import {
  createControlAdapterRegistry,
  normalizeCapabilitiesParams,
  normalizeSendPromptParams,
  provideControlService,
} from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

const BRIDGE = { plugin: "@fuyu/mobile-bridge" };
const SOURCE = Symbol.for("fuyu.plugin-source");

function fakeCtx(probes = new Map(), sendHandler = null) {
  const rustCalls = [];
  const emitted = [];
  const effects = [];
  const providedSeams = new Map();
  let providedImpl = null;

  const ctx = {
    loader: { entries: () => [{ options: { id: "@fuyu/mobile-bridge", [SOURCE]: { source: "market", official: true } } }] },
    rust: {
      call: async (method, params) => {
        rustCalls.push({ method, params });
        if (method === "agents.control.probe") {
          const key = `${params.provider}:${params.sessionId}`;
          return probes.get(key) ?? {
            provider: params.provider,
            sessionId: params.sessionId,
            controlTier: "L3",
            canReadHistory: true,
            canApprove: true,
            canSendPrompt: false,
            canSwitchEffort: false,
            needsUnlock: true,
            running: true,
            cwd: "/work/fuyu",
            title: "Demo",
            hostApp: "Claude",
          };
        }
        if (method === "agents.control.interrupt") {
          return params.sessionId === "tmux-busy" ? { stopped: true, mode: "tmux" } : { stopped: false, errorCode: "NOT_RUNNING", message: "idle" };
        }
        if (method === "agents.control.sendL1") {
          if (sendHandler) return sendHandler(params);
          return { accepted: true, tierUsed: "L1", mode: "tmux" };
        }
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: {
      provide: (def, impl) => {
        assert.equal(def, agentsControlV1);
        providedImpl = impl;
        return {
          emit: (event, data) => emitted.push({ event, data }),
        };
      },
    },
    provide: (name, value) => {
      providedSeams.set(name, value);
    },
    effect: (fn) => {
      effects.push(fn);
    },
  };

  return {
    ctx,
    rustCalls,
    emitted,
    effects,
    providedSeams,
    getImpl: () => providedImpl,
  };
}

test("normalizeCapabilitiesParams and normalizeSendPromptParams validate inputs strictly", () => {
  assert.deepEqual(normalizeCapabilitiesParams({ provider: "claudeCode", sessionId: "s-1" }), {
    provider: "claudeCode",
    sessionId: "s-1",
  });
  assert.throws(() => normalizeCapabilitiesParams({ provider: "claudeCode", sessionId: "../x" }), { code: "bad-params" });
  assert.throws(() => normalizeCapabilitiesParams({ provider: "", sessionId: "s-1" }), { code: "bad-params" });

  assert.deepEqual(
    normalizeSendPromptParams({
      provider: "claudeCode",
      sessionId: "s-1",
      text: "run tests",
      effort: "high",
      model: "claude-sonnet-4-6",
      allowForegroundFallback: true,
    }),
    {
      provider: "claudeCode",
      sessionId: "s-1",
      text: "run tests",
      effort: "high",
      model: "claude-sonnet-4-6",
      permissionMode: null,
      allowForegroundFallback: true,
      steer: false,
    },
  );
  assert.throws(() => normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "   " }), { code: "bad-params" });
  assert.throws(() => normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "a".repeat(32 * 1024 + 1) }), { code: "bad-params" });
  assert.throws(() => normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "hi", effort: "--flag" }), { code: "bad-params" });
  assert.throws(() => normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "hi", model: "bad model" }), { code: "bad-params" });
});

test("provideControlService routes L1 > L2 > L3, respects adapter priority, supports switchEffort, and disposes cleanly", async () => {
  const probes = new Map([
    [
      "claudeCode:tmux-1",
      {
        provider: "claudeCode",
        sessionId: "tmux-1",
        controlTier: "L1",
        canReadHistory: true,
        canApprove: true,
        canSendPrompt: true,
        canSwitchEffort: false,
        needsUnlock: false,
        channel: "tmux",
        cwd: "/work/fuyu",
        title: "CLI",
        hostApp: "tmux",
        running: true,
      },
    ],
    [
      "antigravity:gui-1",
      {
        provider: "antigravity",
        sessionId: "gui-1",
        controlTier: "L3",
        canReadHistory: true,
        canApprove: false,
        canSendPrompt: false,
        canSwitchEffort: false,
        needsUnlock: true,
        cwd: "/work/fuyu",
        title: "Antigravity",
        hostApp: "Antigravity",
        running: true,
      },
    ],
  ]);

  const registry = createControlAdapterRegistry();
  const harness = fakeCtx(probes);
  provideControlService(harness.ctx, registry);
  const impl = harness.getImpl();

  const l1Caps = await impl.capabilities({ provider: "claudeCode", sessionId: "tmux-1" }, BRIDGE);
  assert.deepEqual(l1Caps, {
    provider: "claudeCode",
    sessionId: "tmux-1",
    controlTier: "L1",
    canReadHistory: true,
    canApprove: true,
    canSendPrompt: true,
    canSwitchEffort: false,
    needsUnlock: false,
    channel: "tmux",
    canSteer: true,
  });

  const l3Caps = await impl.capabilities({ provider: "antigravity", sessionId: "gui-1" }, BRIDGE);
  assert.equal(l3Caps.controlTier, "L3");
  assert.equal(l3Caps.canSendPrompt, false);
  assert.equal(l3Caps.needsUnlock, true);

  const l3Send = await impl.sendPrompt({ provider: "antigravity", sessionId: "gui-1", text: "hello" }, BRIDGE);
  assert.equal(l3Send.accepted, false);
  assert.equal(l3Send.errorCode, "NO_CONTROL_CHANNEL");

  const adapterEvents = [];
  const offLow = registry.register({
    id: "low-priority",
    provider: "antigravity",
    priority: 10,
    sendPrompt: () => ({ accepted: true, mode: "low" }),
  });
  const offHigh = registry.register({
    id: "antigravity-ax",
    provider: "antigravity",
    priority: 50,
    effortOptions: ["low", "medium", "high"],
    match: (session) => ({ matched: session.hostApp === "Antigravity", canSwitchEffort: true }),
    switchEffort: ({ effort }) => {
      adapterEvents.push(`effort:${effort}`);
      return true;
    },
    sendPrompt: ({ text, effort }) => {
      adapterEvents.push(`send:${effort ?? "none"}:${text}`);
      return { accepted: true, mode: "ax-background" };
    },
  });

  assert.equal(harness.emitted.length, 2);
  assert.deepEqual(impl.listAdapters().adapters.map((a) => a.id), ["antigravity-ax", "low-priority"]);

  const l2Caps = await impl.capabilities({ provider: "antigravity", sessionId: "gui-1" }, BRIDGE);
  assert.deepEqual(l2Caps, {
    provider: "antigravity",
    sessionId: "gui-1",
    controlTier: "L2",
    canReadHistory: true,
    canApprove: false,
    canSendPrompt: true,
    canSwitchEffort: true,
    effortOptions: ["low", "medium", "high"],
    needsUnlock: true,
    adapterId: "antigravity-ax",
  });

  const l2Send = await impl.sendPrompt({
    provider: "antigravity",
    sessionId: "gui-1",
    text: "continue implementation",
    effort: "high",
  }, BRIDGE);
  assert.deepEqual(l2Send, { accepted: true, tierUsed: "L2", mode: "ax-background" });
  assert.deepEqual(adapterEvents, ["effort:high", "send:high:continue implementation"]);

  const l1Send = await impl.sendPrompt({ provider: "claudeCode", sessionId: "tmux-1", text: "status" }, BRIDGE);
  assert.deepEqual(l1Send, { accepted: true, tierUsed: "L1", mode: "tmux" });

  offHigh();
  offLow();
  const afterDispose = await impl.capabilities({ provider: "antigravity", sessionId: "gui-1" }, BRIDGE);
  assert.equal(afterDispose.controlTier, "L3");
  assert.equal(afterDispose.canSendPrompt, false);
  assert.ok(harness.providedSeams.has("agents.controls"));
});

test("L1 delivery failure falls back to L2 only when allowForegroundFallback is true", async () => {
  const probes = new Map([
    [
      "claudeCode:wez-1",
      {
        provider: "claudeCode",
        sessionId: "wez-1",
        controlTier: "L1",
        canReadHistory: true,
        canApprove: true,
        canSendPrompt: true,
        canSwitchEffort: false,
        needsUnlock: false,
        channel: "wezterm",
        cwd: "/work/fuyu",
        title: "Claude",
        hostApp: "WezTerm",
        running: true,
      },
    ],
  ]);

  const registry = createControlAdapterRegistry();
  registry.register({
    id: "fallback-adapter",
    provider: "claudeCode",
    priority: 10,
    sendPrompt: () => ({ accepted: true, mode: "l2-fallback" }),
  });

  const harness = fakeCtx(probes, () => ({
    accepted: false,
    tierUsed: null,
    errorCode: "DELIVERY_FAILED",
    message: "wezterm pane closed",
  }));
  provideControlService(harness.ctx, registry);
  const impl = harness.getImpl();

  const strict = await impl.sendPrompt({ provider: "claudeCode", sessionId: "wez-1", text: "ping" }, BRIDGE);
  assert.equal(strict.accepted, false);
  assert.equal(strict.errorCode, "DELIVERY_FAILED");

  const withFallback = await impl.sendPrompt({
    provider: "claudeCode",
    sessionId: "wez-1",
    text: "ping",
    allowForegroundFallback: true,
  }, BRIDGE);
  assert.deepEqual(withFallback, { accepted: true, tierUsed: "L2", mode: "l2-fallback" });
});

test("permission modes and stopping a turn reach Rust only in the safe forms", async () => {
  assert.equal(normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "hi", permissionMode: "plan" }).permissionMode, "plan");
  assert.throws(() => normalizeSendPromptParams({ provider: "claudeCode", sessionId: "s-1", text: "hi", permissionMode: "bypassPermissions" }), { code: "bad-params" });

  const probes = new Map([
    ["claudeCode:cli-1", { provider: "claudeCode", sessionId: "cli-1", controlTier: "L1", canReadHistory: true, canApprove: true, canSendPrompt: true, canSwitchEffort: true, effortOptions: ["low"], permissionModes: ["default", "acceptEdits", "plan"], canInterrupt: false, needsUnlock: false, channel: "claude-cli", running: false }],
    ["claudeCode:tmux-busy", { provider: "claudeCode", sessionId: "tmux-busy", controlTier: "L1", canReadHistory: true, canApprove: true, canSendPrompt: true, canSwitchEffort: false, canInterrupt: true, needsUnlock: false, channel: "tmux", running: true }],
  ]);
  const harness = fakeCtx(probes);
  provideControlService(harness.ctx, createControlAdapterRegistry());
  const impl = harness.getImpl();

  const cli = await impl.capabilities({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE);
  assert.deepEqual(cli.permissionModes, ["default", "acceptEdits", "plan"]);
  assert.equal(cli.canInterrupt, undefined);
  const busy = await impl.capabilities({ provider: "claudeCode", sessionId: "tmux-busy" }, BRIDGE);
  assert.equal(busy.canInterrupt, true);
  assert.equal(busy.permissionModes, undefined);

  await impl.sendPrompt({ provider: "claudeCode", sessionId: "cli-1", text: "look", permissionMode: "plan" }, BRIDGE);
  assert.equal(harness.rustCalls.find((call) => call.method === "agents.control.sendL1").params.permissionMode, "plan");

  assert.deepEqual(await impl.interrupt({ provider: "claudeCode", sessionId: "tmux-busy" }, BRIDGE), { stopped: true, mode: "tmux" });
  assert.deepEqual(await impl.interrupt({ provider: "claudeCode", sessionId: "cli-1" }, BRIDGE), { stopped: false, errorCode: "NOT_RUNNING", message: "idle" });
  await assert.rejects(() => impl.interrupt({ provider: "claudeCode", sessionId: "../x" }, BRIDGE), { code: "bad-params" });
});
