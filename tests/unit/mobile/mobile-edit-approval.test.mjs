import assert from "node:assert/strict";
import { test } from "node:test";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { replyErrorKey } from "../../../src/mobile/src/ui/session/desktopReply.ts";
import { permissionChoices } from "../../../src/mobile/src/core/promptOptions.ts";

const REF = { provider: "claude", sessionId: "s-1" };
const CONFIG = () => ({ enabled: true, desktopName: "Studio", port: 1, lan: true, discoverable: false, relayMode: "off", relayUrl: "", pushMode: "off", pushGatewayUrl: "", allowDesktopControl: true, keepAwake: false });

function build(permission) {
  const sent = [];
  const services = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    control: {
      capabilities: async () => ({ ...REF, canSendPrompt: true, channel: "claude-cli", permissionModes: ["default", "acceptEdits", "plan"] }),
      sendPrompt: async (params) => {
        sent.push(params);
        return { accepted: true };
      },
      interrupt: async () => ({}),
    },
    approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({}), on: () => () => undefined, ...(permission ? { permission } : {}) },
    todos: { list: async () => ({}), on: () => () => undefined },
    system: {},
    appearance: { get: async () => ({}), on: () => () => undefined },
  };
  return { sent, handlers: createHandlers(services, new TranscriptFanout(services), CONFIG, () => "Studio") };
}

const CALLER = { deviceId: "phone-1" };
const send = (handlers, extra) => handlers["control.sendPrompt"]({ ...REF, text: "edit it", ...extra }, CALLER);

const CANNOT = [
  ["none", async () => ({ decideGrant: "none" })],
  ["deny-only", async () => ({ decideGrant: "deny-only" })],
  ["status unreadable", async () => {
    throw new Error("down");
  }],
  ["old desktop without a permission method", null],
];
const CAN = [
  ["allow-and-deny", async () => ({ decideGrant: "allow-and-deny" })],
  ["allow-session-and-deny", async () => ({ decideGrant: "allow-session-and-deny" })],
];

for (const [name, permission] of CANNOT) {
  test(`approval level ${name}: acceptEdits is refused, plan and default still go through`, async () => {
    const { handlers, sent } = build(permission);
    await assert.rejects(send(handlers, { permissionMode: "acceptEdits", clientId: "a" }), (error) => error.code === "PERMISSION_DENIED");
    assert.equal(sent.length, 0);
    await send(handlers, { permissionMode: "plan", clientId: "b" });
    await send(handlers, { permissionMode: "default", clientId: "c" });
    await send(handlers, { clientId: "d" });
    assert.deepEqual(sent.map((item) => item.permissionMode), ["plan", "default", undefined]);
  });

  test(`approval level ${name}: capabilities no longer offer acceptEdits`, async () => {
    const { handlers } = build(permission);
    const caps = await handlers["control.capabilities"](REF, CALLER);
    assert.deepEqual(caps.permissionModes, ["default", "plan"]);
    assert.deepEqual(permissionChoices(caps), ["default", "plan"]);
  });
}

for (const [name, permission] of CAN) {
  test(`approval level ${name}: acceptEdits goes through and stays offered`, async () => {
    const { handlers, sent } = build(permission);
    await send(handlers, { permissionMode: "acceptEdits", clientId: "a" });
    assert.equal(sent[0].permissionMode, "acceptEdits");
    const caps = await handlers["control.capabilities"](REF, CALLER);
    assert.deepEqual(caps.permissionModes, ["default", "acceptEdits", "plan"]);
  });
}

test("an unknown permission mode is still a bad parameter and nothing is sent", async () => {
  const { handlers, sent } = build(async () => ({ decideGrant: "allow-and-deny" }));
  for (const mode of ["bypassPermissions", "dontAsk", "ACCEPTEDITS"]) {
    await assert.rejects(async () => send(handlers, { permissionMode: mode }), (error) => error.code === "BAD_PARAMS");
  }
  assert.equal(sent.length, 0);
});

test("the phone turns a refused permission mode into a plain sentence", () => {
  assert.equal(replyErrorKey("PERMISSION_DENIED"), "replyErrNoApprove");
});
