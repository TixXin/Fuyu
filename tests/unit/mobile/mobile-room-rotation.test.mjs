import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { candidatesFor, createIdentity, decodePairing, HandshakeError, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { createRelayServer } from "../../../packages/mobile-relay/src/relay.mjs";
import { connectRelayClient } from "../../../packages/mobile-relay/test/wsClient.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { agentsControlV1, agentsTranscriptV1, agentsV1, appearanceV1, approvalsV1, systemControlV1, todosV1 } from "../../../packages/plugin-services/src/index.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-room-rotation-"));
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
  const rl = createInterface({ input: fromHost });
  rl.on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    try {
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    vault,
    close: () => {
      rl.close();
      fromHost.end();
      toHost.end();
    },
  };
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

async function until(check, timeoutMs = 8000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return null;
}

async function roomHasDesktop(relayPort, roomId) {
  const probe = await connectRelayClient(relayPort);
  try {
    if (probe.statusCode !== 101) throw new Error(`unexpected relay status ${probe.statusCode}`);
    probe.sendJson({ type: "join", roomId, deviceId: `probe_${Math.random().toString(36).slice(2, 10)}`, role: "mobile" });
    const msg = await probe.nextMessage();
    if (msg.body.type !== "joined") return false;
    return (msg.body.peers ?? []).some((peer) => peer.role === "desktop");
  } finally {
    probe.destroy();
  }
}

function mergeEndpoints(base, welcome) {
  const next = welcome?.endpoints;
  if (!next || typeof next !== "object") return base;
  return {
    lan: Array.isArray(next.lan) && next.lan.length ? next.lan : base.lan,
    tailscale: Array.isArray(next.tailscale) && next.tailscale.length ? next.tailscale : base.tailscale,
    relay: next.relay && typeof next.relay.url === "string" && typeof next.relay.room === "string" ? next.relay : base.relay,
  };
}

class SimPhone {
  constructor(identity, deviceId, deviceName) {
    this.identity = identity;
    this.deviceId = deviceId;
    this.deviceName = deviceName;
    this.desktop = null;
    this.endpoints = null;
    this.client = null;
    this.kind = null;
    this.connectedRoom = null;
    this.state = "idle";
    this.error = null;
    this.active = true;
    this.reconnecting = false;
    this.retryTimer = null;
  }

  static async create(deviceId, deviceName = deviceId) {
    return new SimPhone(await createIdentity(), deviceId, deviceName);
  }

  async pair(qrText) {
    const decoded = decodePairing(qrText);
    this.desktop = decoded.desktop;
    this.endpoints = decoded.endpoints;
    const client = new MobileClient({ identity: this.identity, deviceId: this.deviceId, deviceName: this.deviceName, desktop: this.desktop });
    const dialedRoom = decoded.endpoints.relay?.room ?? null;
    const result = await client.connect(candidatesFor(this.endpoints), { pairingToken: decoded.token });
    this.endpoints = mergeEndpoints(this.endpoints, result.welcome);
    this.adopt(client, result.kind, result.kind === "relay" ? dialedRoom : null);
    return decoded;
  }

  adopt(client, kind, room = null) {
    this.client = client;
    this.kind = kind;
    this.connectedRoom = room;
    this.state = "online";
    this.error = null;
    client.onClose(() => {
      if (this.client !== client) return;
      this.client = null;
      this.kind = null;
      this.connectedRoom = null;
      this.state = "offline";
      if (this.active) this.scheduleReconnect(30);
    });
  }

  scheduleReconnect(ms) {
    clearTimeout(this.retryTimer);
    this.retryTimer = setTimeout(() => {
      void this.reconnect();
    }, ms);
  }

  async reconnect() {
    if (!this.active || this.reconnecting || this.client?.connected || !this.desktop || !this.endpoints) return;
    clearTimeout(this.retryTimer);
    this.reconnecting = true;
    const client = new MobileClient({ identity: this.identity, deviceId: this.deviceId, deviceName: this.deviceName, desktop: this.desktop });
    const dialedRoom = this.endpoints.relay?.room ?? null;
    try {
      const result = await client.connect(candidatesFor(this.endpoints));
      if (!this.active) {
        client.close();
        return;
      }
      this.endpoints = mergeEndpoints(this.endpoints, result.welcome);
      this.adopt(client, result.kind, result.kind === "relay" ? dialedRoom : null);
    } catch (err) {
      client.close();
      if (err instanceof HandshakeError && err.code === "DENIED") {
        this.active = false;
        this.error = "NOT_PAIRED";
        this.state = "offline";
      } else if (this.active) {
        this.scheduleReconnect(80);
      }
    } finally {
      this.reconnecting = false;
    }
  }

  setOffline() {
    this.active = false;
    clearTimeout(this.retryTimer);
    const current = this.client;
    this.client = null;
    this.kind = null;
    this.connectedRoom = null;
    this.state = "offline";
    current?.close();
  }

  async setOnline() {
    this.active = true;
    await this.reconnect();
  }

  async unpairSelf() {
    this.active = false;
    clearTimeout(this.retryTimer);
    if (this.client) await this.client.request("device.unpair");
    this.setOffline();
  }

  destroy() {
    this.setOffline();
  }
}

let packedCache = null;

function stubService(def, overrides = {}) {
  const unused = async () => ({});
  return { ...Object.fromEntries(Object.keys(def.methods ?? {}).map((name) => [name, unused])), ...overrides };
}

async function setupBridge(tag) {
  if (!packedCache) {
    packedCache = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  }
  const packed = packedCache;
  const hostDir = join(scratch, `host-${tag}`);
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const relay = createRelayServer({ env: { FUYU_RELAY_MODE: "official" }, config: { port: 0, host: "127.0.0.1", metricsPort: 0, maxUpgradesPerWindow: 1000 } });
  const rust = fakeRust();
  let host = null;
  try {
    const { port: relayPort } = await relay.listen();
    host = await startHost({ dir: hostDir, appVersion: "0.5.0", rpc: rust.rpc });
    host.ctx.services.provide(todosV1, stubService(todosV1, { list: async () => ({ date: "2026-12-13", todos: [], scheduled: [], activeTodoId: null }), days: async () => ({ days: [] }) }));
    host.ctx.services.provide(agentsV1, stubService(agentsV1, { sessions: async () => ({ sessions: [], others: [], updatedAt: 1 }), remoteHosts: async () => ({ hosts: [] }) }));
    host.ctx.services.provide(agentsTranscriptV1, stubService(agentsTranscriptV1, { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), subscribe: async () => ({ watching: true, subscriptions: 1 }), unsubscribe: async () => ({ watching: false, subscriptions: 0 }), toolOutput: async () => ({ found: false, output: "", totalBytes: 0, truncated: false }) }));
    host.ctx.services.provide(agentsControlV1, stubService(agentsControlV1, { capabilities: async () => ({ canSendPrompt: true }), listAdapters: async () => ({ adapters: [] }), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true, mode: "tmux" }) }));
    host.ctx.services.provide(approvalsV1, stubService(approvalsV1, { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }), attend: async (p) => p, submit: async () => ({ id: 1, decision: "ask", reason: "handedBack" }) }));
    host.ctx.services.provide(systemControlV1, stubService(systemControlV1));
    host.ctx.services.provide(appearanceV1, stubService(appearanceV1, { get: async () => ({ jellyfishStyle: "neon", at: 1 }), current: async () => ({ jellyfishStyle: "neon", at: 1 }), themes: async () => [], moods: async () => [] }));
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    return {
      relay,
      relayPort,
      rust,
      host,
      call,
      stop: async () => {
        await call("setConfig", { enabled: false }).catch(() => undefined);
        await host.stop();
        rust.close();
        await relay.close();
      },
    };
  } catch (error) {
    await host?.stop().catch(() => undefined);
    rust.close();
    await relay.close().catch(() => undefined);
    throw error;
  }
}

test("S-06.4 & S-06.3: ephemeral QR pairing rooms close on cancel and unpairing rotates rooms in parallel without losing online or offline relay-only phones", async () => {
  const env = await setupBridge("rotate");
  const phoneA = await SimPhone.create("phone-rot-a", "Phone A");
  const phoneB = await SimPhone.create("phone-rot-b", "Phone B");
  const phoneC = await SimPhone.create("phone-rot-c", "Phone C");
  try {
    const relayUrl = `ws://127.0.0.1:${env.relayPort}/ws`;
    const started = await env.call("setConfig", {
      enabled: true,
      lan: false,
      discoverable: false,
      relayMode: "custom",
      relayUrl,
    });
    assert.equal(started.running, true, JSON.stringify(started.error));
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));

    const qr1 = decodePairing((await env.call("startPairing")).pairing.code);
    const qrRoom1 = qr1.endpoints.relay.room;
    assert.ok(qrRoom1.startsWith("r2-"));
    assert.ok(await until(() => roomHasDesktop(env.relayPort, qrRoom1)));
    await env.call("cancelPairing");
    assert.ok(await until(async () => !(await roomHasDesktop(env.relayPort, qrRoom1))));

    for (const phone of [phoneA, phoneB, phoneC]) {
      const qrText = (await env.call("startPairing")).pairing.code;
      const qrDecoded = await phone.pair(qrText);
      assert.equal(phone.state, "online");
      assert.ok(phone.endpoints.relay.room.startsWith("r2-"));
      assert.notEqual(phone.endpoints.relay.room, qrDecoded.endpoints.relay.room);
    }

    const roomR1 = phoneB.endpoints.relay.room;
    assert.equal(phoneC.endpoints.relay.room, roomR1);

    phoneC.setOffline();
    assert.ok(await until(async () => (await env.call("state")).devices.find((d) => d.id === "phone-rot-c")?.link === null));
    assert.ok(await until(() => phoneA.state === "online" && phoneA.connectedRoom === roomR1 && phoneB.state === "online" && phoneB.connectedRoom === roomR1));

    await env.call("revoke", { id: "phone-rot-a" });
    assert.ok(await until(() => phoneA.error === "NOT_PAIRED"));
    assert.ok(await until(() => phoneB.state === "online" && phoneB.endpoints.relay.room !== roomR1));

    const roomR2 = phoneB.endpoints.relay.room;
    assert.ok(roomR2.startsWith("r2-"));
    assert.ok(await until(() => roomHasDesktop(env.relayPort, roomR1)));
    assert.ok(await until(() => roomHasDesktop(env.relayPort, roomR2)));

    await env.call("setConfig", { enabled: false });
    await env.call("setConfig", { enabled: true });
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));
    assert.ok(await until(() => roomHasDesktop(env.relayPort, roomR1)));

    await phoneC.setOnline();
    assert.ok(await until(() => phoneC.state === "online" && phoneC.endpoints.relay.room === roomR2));

    assert.ok(await until(async () => !(await roomHasDesktop(env.relayPort, roomR1))));
    assert.ok(await until(() => phoneB.state === "online" && phoneB.connectedRoom === roomR2 && phoneC.state === "online" && phoneC.connectedRoom === roomR2));
    assert.equal((await phoneC.client.request("desktop.about")).protocol, 1);

    await phoneB.unpairSelf();
    assert.ok(await until(() => phoneC.state === "online" && phoneC.endpoints.relay.room !== roomR2));
    const roomR3 = phoneC.endpoints.relay.room;
    assert.ok(roomR3.startsWith("r2-"));
    assert.ok(await until(async () => !(await roomHasDesktop(env.relayPort, roomR2))));
    assert.ok(await until(() => phoneC.state === "online" && phoneC.connectedRoom === roomR3));
  } finally {
    phoneA.destroy();
    phoneB.destroy();
    phoneC.destroy();
    await env.stop();
  }
});

test("S-06.3 expiry fallback: an unconfirmed phone offline past retiring room expiry recovers the new room over same-Wi-Fi LAN direct", async () => {
  const env = await setupBridge("expiry");
  const phone1 = await SimPhone.create("phone-exp-1", "Phone 1");
  const phone2 = await SimPhone.create("phone-exp-2", "Phone 2");
  try {
    const relayUrl = `ws://127.0.0.1:${env.relayPort}/ws`;
    let lanPort = 0;
    let started = null;
    for (let attempt = 0; attempt < 5 && (!started || started.error === "PORT_IN_USE"); attempt += 1) {
      lanPort = await freePort();
      started = await env.call("setConfig", { enabled: true, lan: true, port: lanPort, discoverable: false, relayMode: "custom", relayUrl });
    }
    assert.equal(started.running, true, JSON.stringify(started.error));
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));

    for (const phone of [phone1, phone2]) {
      const qrText = (await env.call("startPairing")).pairing.code;
      await phone.pair(qrText);
      assert.equal(phone.state, "online");
    }

    const oldRoom = phone2.endpoints.relay.room;
    phone2.setOffline();
    assert.ok(await until(async () => (await env.call("state")).devices.find((d) => d.id === "phone-exp-2")?.link === null));

    await env.call("revoke", { id: "phone-exp-1" });

    await env.call("setConfig", { enabled: false });
    const rawRooms = JSON.parse(env.rust.vault.get(`${ID}\nrelayRooms`));
    for (const entry of rawRooms.retiring) entry.expiresAt = 1;
    env.rust.vault.set(`${ID}\nrelayRooms`, JSON.stringify(rawRooms));
    await env.call("setConfig", { enabled: true });
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));
    assert.equal(await roomHasDesktop(env.relayPort, oldRoom), false);

    phone2.endpoints = { ...phone2.endpoints, lan: [`ws://127.0.0.1:${lanPort}/ws`] };
    await phone2.setOnline();
    assert.ok(await until(() => phone2.state === "online" && phone2.endpoints.relay.room !== oldRoom));
    const recoveredRoom = phone2.endpoints.relay.room;
    assert.ok(recoveredRoom.startsWith("r2-"));

    phone2.setOffline();
    await env.call("setConfig", { lan: false });
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));
    phone2.endpoints = { lan: [], tailscale: [], relay: phone2.endpoints.relay };
    await phone2.setOnline();
    assert.ok(await until(() => phone2.state === "online" && phone2.kind === "relay"));
  } finally {
    phone1.destroy();
    phone2.destroy();
    await env.stop();
  }
});
