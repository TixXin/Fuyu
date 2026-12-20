import assert from "node:assert/strict";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { toBase64Url } from "../../../packages/mobile-client/src/index.mjs";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { SessionAttachmentStore } from "../../../plugins/v3/official/mobile-bridge/src/sessionAttachments.ts";

const scratch = mkdtempSync(join(scratchBase(), "fuyu-att-sec-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function scratchBase() {
  return tmpdir();
}

function callerOf(deviceId = "phone-a", link = "lan") {
  return { deviceId, session: { link: { kind: link } } };
}

function makeServices({ sessions = [{ provider: "claudeCode", sessionId: "s-known" }], caps = { canSendPrompt: true, bringsToFront: false } } = {}) {
  return {
    agents: { sessions: async () => ({ sessions, others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({ messages: [] }), toolOutput: async () => ({ found: false }), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    control: {
      capabilities: async () => caps,
      sendPrompt: async () => ({ accepted: true }),
      interrupt: async () => ({ stopped: true }),
    },
    approvals: { list: async () => ({ approvals: [] }), decide: async () => ({ accepted: true }), on: () => () => undefined },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    context: { on: () => () => undefined },
    system: { setKeepAwake: async () => undefined },
    appearance: { get: async () => ({}), on: () => () => undefined },
  };
}

test("Q-56: all four control.upload* methods require desktop control authorization with DESKTOP_CONTROL_NOT_GRANTED", async () => {
  const root = mkdtempSync(join(scratch, "gate-"));
  const store = new SessionAttachmentStore(root);
  const services = makeServices();
  let allowDesktopControl = false;
  const handlers = createHandlers(
    services,
    new TranscriptFanout(services),
    () => ({ ...DEFAULT_CONFIG, allowDesktopControl }),
    () => "Test Mac",
    {},
    {},
    store,
  );

  await assert.rejects(
    async () => handlers["control.uploadStart"]({ provider: "claudeCode", sessionId: "s-known", name: "a.txt", bytes: 4 }, callerOf()),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );
  assert.equal(readdirSync(root).length, 0, "denied uploadStart must not create any directory or file");

  allowDesktopControl = true;
  const started = await handlers["control.uploadStart"]({ provider: "claudeCode", sessionId: "s-known", name: "a.txt", bytes: 4 }, callerOf());

  allowDesktopControl = false;
  await assert.rejects(
    async () => handlers["control.uploadChunk"]({ upload: started.upload, index: 0, data: toBase64Url(Buffer.from("abcd")) }, callerOf()),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );
  await assert.rejects(
    async () => handlers["control.uploadDone"]({ upload: started.upload }, callerOf()),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );
  await assert.rejects(
    async () => handlers["control.uploadCancel"]({ upload: started.upload }, callerOf()),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );

  const deniedServices = makeServices({ caps: { canSendPrompt: false, reasonCode: "DESKTOP_CONTROL_NOT_GRANTED" } });
  const deniedHandlers = createHandlers(
    deniedServices,
    new TranscriptFanout(deniedServices),
    () => ({ ...DEFAULT_CONFIG, allowDesktopControl: true }),
    () => "Test Mac",
    {},
    {},
    store,
  );
  await assert.rejects(
    async () => deniedHandlers["control.uploadStart"]({ provider: "claudeCode", sessionId: "s-known", name: "b.txt", bytes: 4 }, callerOf("phone-b")),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );
});

test("Q-56: control.uploadStart rejects unknown sessions before touching disk", async () => {
  const root = mkdtempSync(join(scratch, "unknown-session-"));
  const store = new SessionAttachmentStore(root);
  const services = makeServices({ sessions: [{ provider: "claudeCode", sessionId: "s-known" }] });
  const handlers = createHandlers(
    services,
    new TranscriptFanout(services),
    () => ({ ...DEFAULT_CONFIG, allowDesktopControl: true }),
    () => "Test Mac",
    {},
    {},
    store,
  );

  await assert.rejects(
    async () => handlers["control.uploadStart"]({ provider: "claudeCode", sessionId: "s-ghost", name: "a.txt", bytes: 4 }, callerOf()),
    (error) => error.code === "NOT_FOUND",
  );
  await assert.rejects(
    async () => handlers["control.uploadStart"]({ provider: "codex", sessionId: "s-known", name: "a.txt", bytes: 4 }, callerOf()),
    (error) => error.code === "NOT_FOUND",
  );
  assert.equal(readdirSync(root).length, 0, "unknown session must not create any session directory");
});

test("Q-56: limits concurrent pending uploads per device (including concurrent starts and 0-byte files) and counts 0-byte files against quota", async () => {
  const root = mkdtempSync(join(scratch, "pending-limit-"));
  const store = new SessionAttachmentStore(root, {
    maxSessionFiles: 4,
    maxTotalFiles: 6,
    activeGraceMs: 60_000,
  });

  const concurrent = await Promise.allSettled(
    Array.from({ length: 6 }, (_, i) =>
      store.start({ provider: "claudeCode", sessionId: "s-known", name: `empty-${i}.txt`, bytes: 0 }, callerOf("phone-a")),
    ),
  );
  const fulfilled = concurrent.filter((item) => item.status === "fulfilled");
  const busy = concurrent.filter((item) => item.status === "rejected" && item.reason?.code === "BUSY");
  assert.equal(fulfilled.length, 3, "at most 3 concurrent pending uploads per device even when started in parallel with 0 bytes");
  assert.equal(busy.length, 3, "excess parallel starts must fail with BUSY");

  for (const item of fulfilled) {
    store.done({ upload: item.value.upload }, callerOf("phone-a"));
  }

  const fourth = await store.start({ provider: "claudeCode", sessionId: "s-known", name: "empty-4.txt", bytes: 0 }, callerOf("phone-a"));
  store.done({ upload: fourth.upload }, callerOf("phone-a"));

  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "s-known", name: "empty-5.txt", bytes: 0 }, callerOf("phone-a")),
    (error) => error.code === "QUOTA_EXCEEDED",
    "0-byte files must count toward session file quota",
  );
});
