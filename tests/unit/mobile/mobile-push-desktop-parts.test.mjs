import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createPushGatewayClient, pushGatewayBase, wakeMessage } from "../../../packages/mobile-client/src/index.mjs";
import { macMatches, wakeMessage as relayWakeMessage } from "../../../packages/mobile-relay/src/pushGrant.mjs";
import { normalizeConfig } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { createPushQueue, MAX_WAITING, RETRY_DELAYS_MS } from "../../../plugins/v3/official/mobile-bridge/src/pushQueue.ts";
import { readRegisterParams } from "../../../plugins/v3/official/mobile-bridge/src/pushRecord.ts";
import { isAway, transition } from "../../../plugins/v3/official/mobile-bridge/src/pushNotifier.ts";
import { approvalNotice, sessionNotice } from "../../../plugins/v3/official/mobile-bridge/src/pushText.ts";
import { AGENTS as DESKTOP_AGENTS } from "../../../src/desktop/ui/features/agent-status/agents.ts";
import { readBook, writeBook } from "../../../plugins/v3/official/mobile-bridge/src/store.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-push-parts-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeClock() {
  let at = 1_000_000;
  const timers = [];
  return {
    now: () => at,
    schedule: (fn, ms) => {
      const timer = { fn, due: at + ms, cancelled: false };
      timers.push(timer);
      return () => {
        timer.cancelled = true;
      };
    },
    async advance(ms) {
      at += ms;
      for (const timer of timers.filter((item) => !item.cancelled && item.due <= at)) {
        timer.cancelled = true;
        await timer.fn();
      }
      await new Promise((resolve) => setImmediate(resolve));
    },
  };
}

test("a failing gateway is tried three times at most, a full backlog drops the oldest, and gone registrations are dropped at once", async () => {
  const clock = fakeClock();
  const gone = [];
  const queue = createPushQueue({ schedule: clock.schedule, now: clock.now, onGone: (id) => gone.push(id) });
  let tries = 0;
  await queue.add({ deviceId: "p1", deadline: clock.now() + 300_000, send: async () => {
    tries += 1;
    return { ok: false, status: 503, retryable: true };
  } });
  assert.equal(queue.waiting(), 1);
  await clock.advance(RETRY_DELAYS_MS[0]);
  await clock.advance(RETRY_DELAYS_MS[1]);
  await clock.advance(60_000);
  assert.deepEqual([tries, queue.waiting()], [3, 0]);

  for (let i = 0; i < MAX_WAITING + 8; i += 1) await queue.add({ deviceId: `q${i}`, deadline: clock.now() + 300_000, send: async () => { throw new Error("offline"); } });
  assert.equal(queue.waiting(), MAX_WAITING);

  let refused = 0;
  await queue.add({ deviceId: "p2", deadline: clock.now() + 300_000, send: async () => (refused += 1, { ok: false, status: 400, code: "INVALID_BODY", retryable: false }) });
  await queue.add({ deviceId: "p3", deadline: clock.now() + 300_000, send: async () => ({ ok: false, status: 410, code: "TOKEN_GONE" }) });
  await queue.add({ deviceId: "p4", deadline: clock.now() + 300_000, send: async () => ({ ok: false, status: 401, code: "GRANT_EXPIRED" }) });
  await queue.add({ deviceId: "p5", deadline: clock.now() + 1000, send: async () => ({ ok: false, status: 429, retryAfter: 60, retryable: true }) });
  assert.deepEqual([refused, gone], [1, ["p3", "p4"]]);
  queue.stop();
  assert.equal(queue.waiting(), 0);
});

test("the computer signs wakes exactly the way the gateway checks them", async () => {
  const key = new Uint8Array(32).fill(7);
  const bodies = [];
  const client = createPushGatewayClient({ url: "https://push.example.test/base/", now: () => 1234, fetchImpl: async (url, init) => (bodies.push({ url, init }), new Response(JSON.stringify({ ok: true }), { status: 202 })) });
  const envelope = { v: 1, d: "desk-0001", n: "i".repeat(16), c: "c".repeat(40) };
  assert.equal((await client.wake({ grant: "g1.abc", wakeKey: key, kind: "alert", envelope, collapseId: "collapse1", ttlSeconds: 600 })).ok, true);
  const sent = JSON.parse(bodies[0].init.body);
  assert.equal(bodies[0].url, "https://push.example.test/base/v1/wake");
  assert.equal(wakeMessage(sent), relayWakeMessage(sent));
  assert.equal(macMatches(Buffer.from(key).toString("base64url"), relayWakeMessage(sent), sent.mac), true);
  assert.equal(sent.mac, createHmac("sha256", key).update(relayWakeMessage(sent)).digest("base64url"));
  assert.equal(bodies[0].init.headers["x-fuyu-access-code"], undefined);
});

test("the push gateway setting takes https addresses, or http only on this computer", () => {
  assert.equal(normalizeConfig({ pushGatewayUrl: "https://relay.example.com/" }).pushGatewayUrl, "https://relay.example.com");
  assert.equal(normalizeConfig({ pushGatewayUrl: "http://127.0.0.1:8787" }).pushGatewayUrl, "http://127.0.0.1:8787");
  const base = normalizeConfig({ pushGatewayUrl: "https://ok.example.com" });
  for (const bad of ["http://relay.example.com", "wss://relay.example.com/ws", "https://user:pw@relay.example.com", "https://relay.example.com/?token=1", "not a url"]) {
    assert.equal(normalizeConfig({ pushGatewayUrl: bad }, base).pushGatewayUrl, "https://ok.example.com", bad);
  }
  assert.equal(normalizeConfig({ pushGatewayUrl: "" }, base).pushGatewayUrl, "");
  assert.equal(normalizeConfig({}).pushGatewayUrl, "");
  assert.equal(pushGatewayBase("https://[::1]:1/x"), "https://[::1]:1/x");
});

test("a phone's push registration survives a restart, and a damaged one is dropped instead of breaking the device list", () => {
  const push = { platform: "apns", environment: "sandbox", language: "en", kinds: ["approval", "bogus"], grant: "g1.sealed", salt: "c2FsdHNhbHQ", gateway: "https://relay.example.com", expiresAt: 9, registeredAt: 1 };
  const devices = [
    { id: "phone-0000001", name: "A", publicKey: "pk", pairedAt: 1, lastSeenAt: 2, push },
    { id: "phone-0000002", name: "B", publicKey: "pk", pairedAt: 1, lastSeenAt: 2, push: { ...push, grant: 42 } },
  ];
  writeBook(scratch, { desktopId: "desk-00000001", room: "room-00000001", devices });
  const book = readBook(scratch);
  assert.deepEqual(book.devices[0].push, { ...push, kinds: ["approval"] });
  assert.equal("push" in book.devices[1], false);
});

test("register params are checked before anything reaches the gateway", () => {
  assert.deepEqual(readRegisterParams({ platform: "fcm", token: "tok:".padEnd(40, "x") }), { platform: "fcm", token: "tok:".padEnd(40, "x"), environment: "production", language: "en", kinds: ["approval", "attention", "done", "error"] });
  assert.deepEqual(readRegisterParams({ platform: "apns", token: "a".repeat(64), environment: "sandbox", language: "zh-CN", kinds: ["done", "spam"] }).kinds, ["done"]);
  for (const bad of [{ platform: "apns", token: "short" }, { platform: "apns", token: "a b c d e f g h" }, { platform: "apns", token: "a".repeat(64), environment: "dev" }, { platform: "apns", token: "a".repeat(64), kinds: "approval" }]) {
    assert.throws(() => readRegisterParams(bad), { code: "BAD_PARAMS" });
  }
});

test("only a finished turn, a reply wait or a new failure counts, and presence decides who is away", () => {
  assert.deepEqual([transition("working", "done"), transition("working", "yourTurn"), transition("needs", "failed"), transition("failed", "failed"), transition("done", "done"), transition("idle", "working")], ["done", "attention", "error", null, null, null]);
  const session = (deviceId, data) => ({ deviceId, data: new Map(data) });
  assert.equal(isAway([], "p"), true);
  assert.equal(isAway([session("p", [["pushForeground", true]])], "p"), false);
  assert.equal(isAway([session("p", [["pushForeground", false]])], "p"), true);
  assert.equal(isAway([session("p", [])], "p"), false);
  assert.equal(isAway([session("other", [])], "p"), true);
});

test("question approval lock-screen pushes show the first question text, redact secrets, and avoid raw AskUserQuestion", () => {
  const normalized = approvalNotice(
    {
      id: 91,
      kind: "question",
      agent: "claude",
      sessionId: "s-q1",
      toolName: "AskUserQuestion",
      toolInput: {},
      questions: [{ question: "把配置文件放到哪？", multiSelect: false, allowCustom: true, options: [{ label: "根目录" }] }],
    },
    "Studio Mac",
    "zh",
  );
  assert.equal(normalized.title, "Studio Mac · Claude Code 有问题问你");
  assert.equal(normalized.body, "把配置文件放到哪？");
  assert.equal(normalized.body.includes("AskUserQuestion"), false);

  const legacyInput = approvalNotice(
    {
      id: 92,
      kind: "question",
      agent: "claude",
      sessionId: "s-q2",
      toolName: "AskUserQuestion",
      toolInput: { questions: [{ question: "Which database should we migrate first?" }] },
    },
    "Studio Mac",
    "en",
  );
  assert.equal(legacyInput.body, "Which database should we migrate first?");

  const leakedKey = ["sk", "proj", "secretQuestionToken1234567890"].join("-");
  const redacted = approvalNotice(
    {
      id: 93,
      kind: "question",
      agent: "claude",
      sessionId: "s-q3",
      toolName: "AskUserQuestion",
      toolInput: {},
      questions: [{ question: `Use key ${leakedKey} for staging?` }],
    },
    "Studio Mac",
    "en",
  );
  assert.equal(redacted.body.includes(leakedKey), false);
  assert.ok(redacted.body.includes("[REDACTED]"));

  const emptyZh = approvalNotice(
    { id: 94, kind: "question", agent: "claude", sessionId: "s-q4", toolName: "AskUserQuestion", toolInput: {} },
    "Studio Mac",
    "zh",
  );
  const emptyEn = approvalNotice(
    { id: 95, kind: "question", agent: "claude", sessionId: "s-q5", toolName: "AskUserQuestion", toolInput: {} },
    "Studio Mac",
    "en",
  );
  assert.equal(emptyZh.body, "点开回答");
  assert.equal(emptyEn.body, "Tap to answer");
});

test("Q-28: push titles resolve every desktop agent provider from the shared desktop agent list plus legacy aliases", () => {
  for (const [provider, info] of Object.entries(DESKTOP_AGENTS)) {
    const notice = approvalNotice(
      { id: 101, kind: "permission", agent: provider, sessionId: "s-1", toolName: "Bash", toolInput: {} },
      "Studio",
      "zh",
    );
    assert.equal(notice.title, `Studio · ${info.label} 等你批准`, `provider ${provider}`);
  }
  const sessionMimo = sessionNotice(
    "done",
    { provider: "mimo", sessionId: "s-mimo", title: null },
    "Studio",
    "en",
  );
  assert.equal(sessionMimo.title, "Studio · MiMo Code finished this turn");
  for (const [alias, expected] of [["claude", "Claude Code"], ["claude-code", "Claude Code"], ["agy", "Antigravity"], ["gemini", "Gemini"], ["deepseek", "DeepSeek"]]) {
    const notice = approvalNotice(
      { id: 102, kind: "permission", agent: alias, sessionId: "s-2", toolName: "Bash", toolInput: {} },
      "Studio",
      "en",
    );
    assert.equal(notice.title, `Studio · ${expected} needs your approval`, `alias ${alias}`);
  }
});
