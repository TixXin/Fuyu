import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, connect as tcpConnect } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createIdentity, decodePairing, HandshakeError, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { createRelayServer } from "../../../packages/mobile-relay/src/relay.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { check, installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { agentsControlV1, agentsTranscriptV1, agentsV1, appearanceV1, approvalsV1, systemControlV1, todosV1 } from "../../../packages/plugin-services/src/index.mjs";
import { DEFAULT_CONFIG, normalizeConfig } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { createPairPrompt } from "../../../plugins/v3/official/mobile-bridge/src/pairPrompt.ts";
import { encodeQr } from "../../../plugins/v3/official/mobile-bridge/src/qr.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-e113-mobile-bridge-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const methods = {
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}\n`)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}\n${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => {
      vault.set(`${plugin}\n${name}`, value);
      return { names: [] };
    },
    "pluginKernel.secretRemove": ({ plugin, name }) => {
      vault.delete(`${plugin}\n${name}`);
      return { names: [] };
    },
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    try {
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), vault };
}

function freePort() {
  return new Promise((resolve) => {
    const server = createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function portOpen(port) {
  return new Promise((resolve) => {
    const socket = tcpConnect(port, "127.0.0.1");
    socket.once("connect", () => {
      socket.destroy();
      resolve(true);
    });
    socket.once("error", () => resolve(false));
  });
}

async function until(check, timeoutMs = 5000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  return null;
}

test("mobile-bridge config: on by default, junk ignored, relay needs a ws address", () => {
  assert.deepEqual([DEFAULT_CONFIG.enabled, DEFAULT_CONFIG.allowDesktopControl, DEFAULT_CONFIG.keepAwake], [true, true, true]);
  assert.equal(DEFAULT_CONFIG.relayMode, "off");
  const config = normalizeConfig({ port: 80, relayMode: "official", relayUrl: "https://x.example.com", enabled: "yes", desktopName: ` ${"n".repeat(80)} ` });
  assert.equal(config.port, DEFAULT_CONFIG.port);
  assert.equal(config.relayMode, "off");
  assert.equal(config.relayUrl, "");
  assert.equal(config.enabled, true);
  assert.equal(config.desktopName.length, 64);
  assert.equal(normalizeConfig({ relayUrl: "wss://relay.example.com/ws?room=1" }).relayUrl, "");
  assert.equal(normalizeConfig({ relayUrl: "wss://relay.example.com/ws" }).relayUrl, "wss://relay.example.com/ws");
  assert.equal(DEFAULT_CONFIG.discoverable, false);
  assert.equal(normalizeConfig({ discoverable: true }).discoverable, true);
});

test("a pair request is answered from the island buttons, and a phone that leaves or a second phone never gets a yes", async () => {
  const shown = [];
  const removed = [];
  const timers = [];
  let press = null;
  const ctx = {
    activities: {
      start: async (id, fields) => shown.push({ id, fields }),
      remove: async (id) => removed.push(id),
      onPress: (listener) => (press = listener),
    },
    settings: { open: async () => undefined },
    setTimeout: (run, ms) => {
      timers.push({ run, ms });
      return async () => undefined;
    },
  };
  const prompt = createPairPrompt(ctx, () => undefined);
  const request = (name) => ({ deviceId: `id-${name}`, name, publicKey: "pk", code: "042917", link: "lan", signal: new AbortController().signal });

  const allowed = prompt.ask(request("Pixel"));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(prompt.view().code, "042917");
  assert.deepEqual(shown[0].fields.buttons.map((button) => button.id), ["allow:042917", "deny:042917"]);
  assert.match(shown[0].fields.body, /042917/);
  assert.equal(await prompt.ask(request("Other")), false);
  press({ id: "pair-request", button: "allow:042917" });
  assert.equal(await allowed, true);
  assert.equal(prompt.view(), null);
  assert.deepEqual(removed, ["pair-request"]);

  const denied = prompt.ask(request("Pixel"));
  press({ id: "pair-request", button: "deny:042917" });
  assert.equal(await denied, false);

  const leaving = new AbortController();
  const gone = prompt.ask({ ...request("Pixel"), signal: leaving.signal });
  leaving.abort();
  assert.equal(await gone, false);
  assert.equal(prompt.answer(true), false);

  const ignored = prompt.ask(request("Pixel"));
  assert.equal(timers.at(-1).ms, 60_000);
  timers.at(-1).run();
  assert.equal(await ignored, false);
});

test("a pair request drops down as an island card with the check code, and its Allow and Deny buttons answer it", async () => {
  const cards = [];
  const started = [];
  let onAction = null;
  const ctx = {
    activities: { start: async (id) => started.push(id), remove: async () => undefined, onPress: () => undefined },
    settings: { open: async () => undefined },
    setTimeout: () => async () => undefined,
  };
  const notices = {
    notify: async (params) => {
      cards.push(params);
      return { shown: true };
    },
    on: (event, listener) => (onAction = listener),
  };
  const prompt = createPairPrompt(ctx, () => undefined, notices);
  const request = { deviceId: "id-iPhone", name: "iPhone", publicKey: "pk", code: "055477", link: "lan", signal: new AbortController().signal };

  const allowed = prompt.ask(request);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(cards.length, 1);
  assert.match(cards[0].body, /055477/);
  assert.equal(cards[0].durationMs, 60_000);
  assert.equal(cards[0].actions.length, 2);
  assert.deepEqual(started, [], "no collapsed-strip activity when the card was shown");
  onAction({ pluginId: "@other/plugin", action: cards[0].actions[0] });
  assert.ok(prompt.view(), "another plugin's button does not answer");
  onAction({ pluginId: "@fuyu/mobile-bridge", action: cards[0].actions[0] });
  assert.equal(await allowed, true);

  const denied = prompt.ask(request);
  await new Promise((resolve) => setImmediate(resolve));
  onAction({ pluginId: "@fuyu/mobile-bridge", action: cards[1].actions[1] });
  assert.equal(await denied, false);

  notices.notify = async () => ({ shown: false });
  const muted = prompt.ask(request);
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(started, ["pair-request"], "falls back to the island activity when the card is not shown");
  prompt.answer(false);
  assert.equal(await muted, false);
});

test("the pairing QR encoder keeps the matrix that a phone camera decodes", () => {
  const digest = (text) => {
    const matrix = encodeQr(text);
    const bits = Array.from({ length: matrix.size * matrix.size }, (_, i) => (matrix.dark(i % matrix.size, Math.floor(i / matrix.size)) ? "1" : "0")).join("");
    return { version: matrix.version, mask: matrix.mask, hash: createHash("sha256").update(bits).digest("hex").slice(0, 16) };
  };
  const finder = encodeQr("HELLO");
  for (const [x, y] of [[0, 0], [14, 0], [0, 14]]) assert.ok(finder.dark(x, y) && finder.dark(x + 6, y + 6) && !finder.dark(x + 1, y + 1));
  assert.deepEqual(digest("HELLO"), QR_VECTORS.hello);
  assert.deepEqual(digest(`fuyu-pair:1:${"x".repeat(120)}`), QR_VECTORS.pair);
  assert.deepEqual(digest(`中文 ok ${"y".repeat(300)}`), QR_VECTORS.utf8);
  assert.throws(() => encodeQr("q".repeat(3000)), RangeError);
});

test("mobile-bridge host: pairs a phone, serves its calls, revokes it and closes the port when switched off", async () => {
  const result = await check(PLUGIN_DIR, { official: true, allowExperimental: false });
  assert.deepEqual(result.errors, []);
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  assert.deepEqual(packed.manifest.fuyu.permissions, ["approvals:read", "approvals:decide", "system:read", "system:power", "system:audio", "system:display", "computer:read", "computer:control", "agents:transcript"]);
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });

  const relay = createRelayServer({ env: {}, config: { port: 0, host: "127.0.0.1" } });
  const { port: relayPort } = await relay.listen();
  const port = await freePort();
  const rust = fakeRust();
  const awake = [];
  const decided = [];
  const attending = [];
  mkdirSync(join(hostDir, "data", "@fuyu", "mobile-bridge"), { recursive: true });
  writeFileSync(join(hostDir, "data", "@fuyu", "mobile-bridge", "config.json"), JSON.stringify({ configVersion: 1, enabled: false, allowDesktopControl: false, keepAwake: false }));
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", rpc: rust.rpc });
  try {
    host.ctx.services.provide(todosV1, {
      list: async () => ({ date: "2026-12-10", todos: [{ id: "t1", title: "Ship E113.5", completed: false, createdAt: 0 }], scheduled: [], activeTodoId: null }),
      days: async () => ({ days: [] }),
      add: async ({ title }) => ({ id: "t2", title, completed: false, createdAt: 0 }),
      update: async (params) => ({ ...params, createdAt: 0 }),
      remove: async ({ id }) => ({ id }),
      note: async () => ({ date: "2026-12-10", note: "" }),
      setNote: async () => ({ date: "2026-12-10", note: "" }),
    });
    host.ctx.services.provide(agentsV1, {
      sessions: async () => ({
        sessions: [
          { key: "claude:1", provider: "claude", sessionId: "s1", title: "E113", phase: "running", light: "working", lastReply: "Fixed the port release.", turnStartedAt: 1_000 },
          { key: "codex:2", provider: "codex", sessionId: "s2", title: "Old", phase: "completed", light: "done" },
        ],
        others: [],
      }),
      usage: async () => ({}),
      focus: async () => ({ ok: true }),
      remoteHosts: async () => ({ hosts: [] }),
    });
    const transcript = host.ctx.services.provide(agentsTranscriptV1, {
      tail: async (params) => ({ ...params, mode: "full", messages: [], nextCursor: null, hasMore: false }),
      subscribe: async () => ({ watching: true, subscriptions: 1 }),
      unsubscribe: async () => ({ watching: false, subscriptions: 0 }),
      toolOutput: async (params) => ({ ...params, found: true, output: "all of it", totalBytes: 9, truncated: false }),
    });
    const prompts = [];
    host.ctx.services.provide(agentsControlV1, {
      ...Object.fromEntries(["newSessionOptions", "startSession", "forgetDevice", "newSessionLog"].map((name) => [name, async () => ({})])),
      capabilities: async () => ({ canSendPrompt: true }),
      listAdapters: async () => ({ adapters: [] }),
      sendPrompt: async (params) => (prompts.push(params.permissionMode ? `${params.text} [${params.permissionMode}]` : params.text), { accepted: true }),
      interrupt: async (params) => ({ stopped: params.sessionId === "s1", mode: "tmux" }),
      slashCommands: async (params) => ({ ...params, commands: params.provider === "claude" ? [{ name: "/compact", description: "Compact", source: "builtin" }] : [] }),
    });
    const waitingApprovals = [{ id: 7, agent: "claude", sessionId: "s1" }, { id: 8, agent: "claude", sessionId: "s1" }, { id: 9, agent: "codex", sessionId: "s1" }];
    const approvals = host.ctx.services.provide(approvalsV1, {
      list: async () => ({ approvals: waitingApprovals, at: 0 }),
      decide: async (params) => {
        decided.push(params);
        return { accepted: true, id: params.id, decision: params.decision };
      },
      permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }),
      attend: async (params) => {
        attending.push(params.attending);
        return params;
      },
      submit: async () => ({ id: 1, decision: "ask", reason: "handedBack" }),
    });
    const unused = async () => ({});
    host.ctx.services.provide(systemControlV1, {
      ...Object.fromEntries(["permissions", "snapshot", "levels", "audioOutputs", "stats", "topMemoryApps", "keepAwakeStatus", "setVolume", "setMuted", "setAudioOutput", "setBrightness", "launchApp", "trimMemoryApps", "displays", "radios", "power", "setRadio"].map((name) => [name, unused])),
      setKeepAwake: async ({ active }) => {
        awake.push(active);
        return { active, agentActive: false, manualActive: false, keepDisplay: false, manualExpiresAt: null, pluginHolders: [], heldByPlugin: active };
      },
    });
    const appearance = host.ctx.services.provide(appearanceV1, {
      get: async () => ({ jellyfishStyle: "neon", at: 1 }),
      current: async () => ({ jellyfishStyle: "neon", at: 1 }),
      themes: async () => [],
      report: unused,
      setMood: unused,
      clearMood: unused,
      moods: async () => [],
    });
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);

    const idle = await call("state");
    assert.equal(idle.running, false);
    assert.equal(await portOpen(port), false);

    const on = await call("setConfig", { enabled: true, port, discoverable: true, keepAwake: true, relayMode: "custom", relayUrl: `ws://127.0.0.1:${relayPort}/ws` });
    assert.equal(on.running, true, JSON.stringify(on.error));
    assert.equal(on.port, port);
    assert.match(on.fingerprint, /^[0-9A-F]{4}(-[0-9A-F]{4}){4}$/);
    assert.ok([...rust.vault.keys()].some((key) => key === `${ID}\nidentity`));
    assert.ok(await until(async () => (await call("state")).relay?.state === "online"));

    assert.deepEqual(attending, [], "a running bridge without a phone cannot answer approvals");
    const paired = await call("startPairing");
    const code = decodePairing(paired.pairing.code);
    assert.equal(code.endpoints.relay.url, `ws://127.0.0.1:${relayPort}/ws`);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-e113-test", deviceName: "Test phone", desktop: code.desktop });
    const link = await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    assert.equal(link.kind, "lan");
    assert.equal(link.welcome.desktop.id, code.desktop.id);
    assert.ok(link.welcome.endpoints.relay?.url === code.endpoints.relay.url && link.welcome.endpoints.relay?.room !== code.endpoints.relay.room, "encrypted welcome hands out the permanent relay room rather than the ephemeral QR pairing room");

    const about = await phone.request("desktop.about");
    assert.equal(about.controlAllowed, false);
    assert.ok(about.methods.includes("approvals.decide"));
    assert.ok(about.methods.includes("appearance.get"));
    assert.deepEqual(about.features, ["transcript.before", "transcript.stream", "control.attachments", "agents.newSession"]);
    assert.deepEqual(await phone.request("appearance.get"), { jellyfishStyle: "neon", at: 1 });
    const looked = new Promise((resolve) => phone.on("appearance.changed", resolve));
    appearance.emit("changed", { jellyfishStyle: "chunky", at: 2 });
    assert.deepEqual(await looked, { jellyfishStyle: "chunky", at: 2 });
    assert.equal((await phone.request("todos.list")).todos[0].title, "Ship E113.5");
    const [busy, quiet] = (await phone.request("agents.sessions")).sessions;
    assert.equal(busy.sessionId, "s1");
    assert.deepEqual([busy.lastReply, busy.turnStartedAt, busy.pendingApprovals], ["Fixed the port release.", 1_000, 2], "approvals count by provider and session");
    assert.deepEqual(Object.keys(quiet).sort(), ["key", "light", "phase", "provider", "sessionId", "title"], "a session with nothing new keeps the old shape");
    const recount = new Promise((resolve) => phone.on("agents.changed", resolve));
    approvals.emit("arrived", { id: 10, agent: "claude", sessionId: "s1" });
    assert.deepEqual(await recount, { approvals: true });
    assert.deepEqual(await phone.request("approvals.decide", { id: 7, decision: "deny", message: "not now" }), { accepted: true, id: 7, decision: "deny" });
    assert.deepEqual(decided, [{ id: 7, decision: "deny", message: "not now" }]);
    await assert.rejects(phone.request("approvals.decide", { id: 7, decision: "maybe" }), (error) => error.code === "BAD_PARAMS");
    await assert.rejects(phone.request("transcript.tail", { provider: "claude" }), (error) => error.code === "BAD_PARAMS");
    const older = await phone.request("transcript.tail", { provider: "claude", sessionId: "s1", limit: 5, before: "9" });
    assert.deepEqual([older.before, older.limit, older.cursor], ["9", 5, undefined], "before reaches the computer untouched");
    await assert.rejects(phone.request("transcript.tail", { provider: "claude", sessionId: "s1", before: "abc" }), (error) => error.code === "BAD_PARAMS");
    await assert.rejects(phone.request("transcript.tail", { provider: "claude", sessionId: "s1", before: "9", cursor: "3" }), (error) => error.code === "BAD_PARAMS");
    await phone.request("transcript.subscribe", { provider: "claude", sessionId: "s1" });
    const streamed = new Promise((resolve) => phone.on("transcript.stream", resolve));
    transcript.emit("stream", { provider: "claude", sessionId: "other", streamId: "x", phase: "delta", seq: 1, text: "not for this phone" });
    transcript.emit("stream", { provider: "claude", sessionId: "s1", streamId: "y", phase: "delta", seq: 1, text: "hi" });
    assert.deepEqual(await streamed, { provider: "claude", sessionId: "s1", streamId: "y", phase: "delta", seq: 1, text: "hi" }, "only the subscribed session streams to the phone");
    for (let i = 0; i < 2; i += 1) assert.equal((await phone.request("control.sendPrompt", { provider: "claude", sessionId: "s1", text: "ship it", clientId: "phone-msg-1" })).accepted, true);
    await phone.request("control.sendPrompt", { provider: "claude", sessionId: "s1", text: "no id" });
    assert.deepEqual(prompts, ["ship it", "no id"], "a resend with the same id runs once; a request without an id runs as before");
    await phone.request("control.sendPrompt", { provider: "claude", sessionId: "s1", text: "plan it", permissionMode: "plan" });
    assert.equal(prompts.at(-1), "plan it [plan]");
    await assert.rejects(phone.request("control.sendPrompt", { provider: "claude", sessionId: "s1", text: "go", permissionMode: "bypassPermissions" }), (error) => error.code === "BAD_PARAMS");
    assert.deepEqual(await phone.request("control.interrupt", { provider: "claude", sessionId: "s1" }), { stopped: true, mode: "tmux" });
    assert.deepEqual((await phone.request("control.slashCommands", { provider: "claude", sessionId: "s1" })).commands.map((c) => c.name), ["/compact"]);
    const whole = await phone.request("transcript.toolOutput", { provider: "claude", sessionId: "s1", callId: "toolu_1", maxBytes: 1024 * 1024 });
    assert.deepEqual([whole.output, whole.maxBytes], ["all of it", 256 * 1024], "a LAN phone gets at most 256 KiB however much it asks for");
    await assert.rejects(phone.request("transcript.toolOutput", { provider: "claude", sessionId: "s1" }), (error) => error.code === "BAD_PARAMS");

    assert.ok(await until(async () => (await call("state")).devices[0]?.link === "lan"));
    assert.ok(await until(() => awake.at(-1) === true));
    assert.equal(attending.at(-1), true);
    const book = JSON.parse(readFileSync(join(hostDir, "data", "@fuyu", "mobile-bridge", "devices.json"), "utf8"));
    assert.equal(book.devices[0].name, "Test phone");
    assert.ok(!JSON.stringify(book).includes("privateJwk"));

    const closed = new Promise((resolve) => phone.onClose(resolve));
    const revoked = await call("revoke", { id: "phone-e113-test" });
    assert.deepEqual(revoked.devices, []);
    await closed;
    assert.ok(await until(() => awake.at(-1) === false));
    assert.ok(await until(() => attending.at(-1) === false), "nobody can answer once the phone is gone");
    await assert.rejects(phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }]), (error) => error instanceof HandshakeError && error.code === "DENIED");

    const found = new MobileClient({ identity: await createIdentity(), deviceId: "phone-e113-found", deviceName: "Found phone", desktop: code.desktop });
    const asking = found.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairRequest: true, confirmCode: () => true });
    const waiting = await until(async () => (await call("state")).pairRequest);
    assert.equal(waiting.name, "Found phone");
    assert.match(waiting.code, /^\d{6}$/);
    await call("answerPairRequest", { allow: true });
    assert.deepEqual(await asking.then(({ kind, checkCode }) => [kind, checkCode]), ["lan", waiting.code], "both sides showed the same check code");
    assert.equal((await call("state")).pairRequest, null);
    assert.ok(await until(async () => (await call("state")).devices.some((device) => device.id === "phone-e113-found")));
    found.close();

    const off = await call("setConfig", { enabled: false });
    assert.equal(off.running, false);
    assert.equal(await portOpen(port), false);
    assert.ok(await until(async () => relay.getStats().connections === 0));
  } finally {
    await host.stop();
    await relay.close();
  }
});

const QR_VECTORS = {
  hello: { version: 1, mask: 4, hash: "32fbc389880456d5" },
  pair: { version: 8, mask: 2, hash: "2396310eca6778db" },
  utf8: { version: 13, mask: 1, hash: "b369c41b44605cd1" },
};
