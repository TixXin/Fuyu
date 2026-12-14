import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import net from "node:net";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const ROUNDS = 300;
const PARALLEL = 12;
const KEY = Buffer.alloc(16, 7).toString("base64");
const UPGRADE = `Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${KEY}\r\n`;

const TARGETS = {
  "two slashes": "//",
  "three slashes": "///",
  "scheme only": "http://",
  "open bracket": "http://[",
  "bad port": "//a:99999999/ws",
  "lone percent": "/%",
  "percent without slash": "%",
  "control characters": "/\u0001\u007f",
  "too long": `/${"a".repeat(40_000)}`,
  "long but allowed": `//[${"a".repeat(8_000)}`,
  empty: "",
  asterisk: "*",
};
const UNPARSABLE = ["two slashes", "three slashes", "scheme only", "open bracket", "bad port", "long but allowed"];

const BOOT = {
  "direct server": `
    import { createIdentity, DesktopGateway } from "./packages/mobile-client/src/index.mjs";
    import { startDirectServer } from "./packages/mobile-client/src/node/index.mjs";
    const gateway = new DesktopGateway({ identity: await createIdentity(), desktop: { id: "desk-bad-url-01", name: "Mac" } });
    console.log(await startDirectServer({ gateway, desktopId: "desk-bad-url-01", host: "127.0.0.1", port: 0 }).ready);`,
  relay: `
    import { createRelayServer } from "./packages/mobile-relay/src/relay.mjs";
    const relay = createRelayServer();
    console.log((await relay.listen(0, "127.0.0.1")).port);`,
  "relay metrics": `
    import { createMetricsServer } from "./packages/mobile-relay/src/metrics.mjs";
    const server = createMetricsServer(() => ({ ok: true }), () => "ok");
    server.listen(0, "127.0.0.1", () => console.log(server.address().port));`,
};

async function boot(t, script) {
  const child = spawn(process.execPath, ["--input-type=module", "-e", script], { cwd: root, stdio: ["ignore", "pipe", "pipe"] });
  t.after(() => child.kill());
  let errors = "";
  child.stderr.on("data", (chunk) => (errors += chunk));
  const port = await new Promise((resolve, reject) => {
    child.stdout.once("data", (chunk) => resolve(Number(String(chunk).trim())));
    child.once("exit", () => reject(new Error(errors)));
  });
  return { child, port, errors: () => errors };
}

function send(port, text, { reset = false } = {}) {
  return new Promise((resolve) => {
    let reply = "";
    const socket = net.connect(port, "127.0.0.1", () => {
      socket.write(text);
      if (reset) socket.resetAndDestroy();
    });
    socket.setTimeout(3_000, () => {
      reply ||= "timeout";
      socket.resetAndDestroy();
    });
    socket.on("data", (chunk) => {
      reply += chunk;
      socket.resetAndDestroy();
    });
    socket.on("error", (error) => (reply ||= error.code));
    socket.on("close", () => resolve(reply));
  });
}

for (const [name, script] of Object.entries(BOOT)) {
  test(`${name} answers unusable request targets instead of throwing`, { timeout: 120_000 }, async (t) => {
    const { child, port, errors } = await boot(t, script);
    const alive = (after) => assert.equal(child.exitCode, null, `stopped after ${after}: ${errors()}`);
    for (const headers of ["", UPGRADE]) {
      for (const [label, target] of Object.entries(TARGETS)) {
        const request = `GET ${target} HTTP/1.1\r\nHost: x\r\n${headers}\r\n`;
        const kind = `${label}${headers ? " (upgrade)" : ""}`;
        const reply = await send(port, request);
        assert.notEqual(reply, "timeout", `${kind} was left hanging`);
        for (let sent = 0; sent < ROUNDS; sent += PARALLEL) {
          await Promise.all(Array.from({ length: PARALLEL }, (_, at) => send(port, request, { reset: at % 2 === 1 })));
        }
        alive(kind);
        const parsesTarget = name !== "direct server" || headers !== "";
        const reachesHandler = name !== "relay metrics" || headers === "";
        if (parsesTarget && reachesHandler && UNPARSABLE.includes(label)) assert.match(reply, /^HTTP\/1\.1 400 /, kind);
      }
    }
    const known = name === "relay metrics" ? "/metrics" : "/healthz";
    assert.match(await send(port, `GET ${known} HTTP/1.1\r\nHost: x\r\n\r\n`), /^HTTP\/1\.1 200 /);
    alive("every bad target");
  });
}

const JUNK = [null, true, 0, -1, 1e308, "", "x", "r2-", "\u0000", "a".repeat(5_000), [], [null], {}, { v: 2 }, { toString: null }, { length: -1 }, { __proto__: null, constructor: 1 }];
const ID = "junk-device-0001";
const bytes = (length) => Buffer.alloc(length, 1).toString("base64url");
const MESSAGES = {
  join: { type: "join", roomId: "junk-room-00001", deviceId: ID, role: "desktop", accessCode: "", authToken: "", roomProof: { v: 2, pk: bytes(65), ts: 1, nonce: bytes(16), sig: bytes(64) } },
  cipher: { type: "cipher", to: ID, from: ID, iv: bytes(12), tag: bytes(16), data: bytes(64), seq: 1 },
  ping: { type: "ping", ts: 1 },
};
const BODIES = {
  "/v1/push/grant": { platform: "ios", token: "a".repeat(64), environment: "sandbox", lang: "zh", wakeKey: bytes(32), room: bytes(16) },
  "/v1/wake": { grant: `g1.${bytes(60)}`, ts: 1, nonce: bytes(16), kind: "alert", envelope: { v: 1, d: ID, n: bytes(12), c: bytes(64) }, collapseId: bytes(16), ttlSeconds: 60, mac: bytes(32) },
  "/v1/push/revoke": { grant: `g1.${bytes(60)}`, ts: 1, nonce: bytes(16), mac: bytes(32) },
};

function* variants(value) {
  yield* JUNK;
  yield value;
  for (const key of Object.keys(value)) {
    for (const junk of JUNK) yield { ...value, [key]: junk };
    const { [key]: _gone, ...rest } = value;
    yield rest;
    if (value[key] && typeof value[key] === "object") for (const inner of variants(value[key])) yield { ...value, [key]: inner };
  }
}

function frame(text) {
  const body = Buffer.from(text);
  const head = Buffer.alloc(body.length < 126 ? 6 : 8);
  head[0] = 0x81;
  if (body.length < 126) head[1] = 0x80 | body.length;
  else {
    head[1] = 0x80 | 126;
    head.writeUInt16BE(body.length, 2);
  }
  return Buffer.concat([head, body]);
}

async function inBatches(items, run) {
  const list = [...items];
  for (let at = 0; at < list.length; at += PARALLEL) await Promise.all(list.slice(at, at + PARALLEL).map(run));
}

const OPEN = `GET /ws HTTP/1.1\r\nHost: x\r\n${UPGRADE}\r\n`;

function talk(port, messages) {
  return new Promise((resolve) => {
    const socket = net.connect(port, "127.0.0.1", () => socket.write(OPEN));
    socket.once("data", () => {
      for (const message of messages) socket.write(frame(JSON.stringify(message)));
      setTimeout(() => socket.resetAndDestroy(), 15);
    });
    socket.on("error", () => undefined);
    socket.on("close", resolve);
  });
}

test("direct server survives junk messages before and after joining", { timeout: 120_000 }, async (t) => {
  const { child, port, errors } = await boot(t, BOOT["direct server"]);
  const join = { type: "join", role: "mobile", deviceId: ID, roomId: "desk-bad-url-01" };
  for (const message of Object.values(MESSAGES)) {
    await inBatches(variants(message), (junk) => talk(port, [junk]));
    await inBatches(variants(message), (junk) => talk(port, [join, junk]));
  }
  assert.equal(child.exitCode, null, errors());
  assert.equal(errors(), "");
});

test("relay survives junk messages and junk push bodies", { timeout: 120_000 }, async (t) => {
  const { child, port, errors } = await boot(
    t,
    `
    import { createRelayServer } from "./packages/mobile-relay/src/relay.mjs";
    import { pushEnv, testKeys } from "./packages/mobile-relay/test/pushFakes.mjs";
    const off = 1_000_000;
    const relay = createRelayServer({ env: pushEnv(testKeys()), config: { maxConnectionsPerIp: off, maxUpgradesPerWindow: off, maxWakeRequestsPerWindow: off, maxPushGrantsPerWindow: off } });
    console.log((await relay.listen(0, "127.0.0.1")).port);`,
  );
  const join = { type: "join", role: "mobile", deviceId: ID, roomId: "junk-room-00001" };
  for (const message of Object.values(MESSAGES)) {
    await inBatches(variants(message), (junk) => talk(port, [junk]));
    await inBatches(variants(message), (junk) => talk(port, [join, junk]));
  }
  const statuses = new Set();
  for (const [path, body] of Object.entries(BODIES)) {
    const texts = [...[...variants(body)].map((value) => JSON.stringify(value)), "", "{", "\u0000", "x".repeat(20_000)];
    await inBatches(texts, async (text) => {
      const reply = await send(port, `POST ${path} HTTP/1.1\r\nHost: x\r\nContent-Length: ${Buffer.byteLength(text)}\r\n\r\n${text}`);
      statuses.add(reply.split(" ")[1]);
    });
  }
  assert.equal(child.exitCode, null, errors());
  assert.equal(errors(), "");
  assert.ok(!statuses.has("500") && !statuses.has("429") && statuses.has("400"), [...statuses].join());
});
