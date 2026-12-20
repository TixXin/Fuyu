import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import WebSocket from "ws";
import { connectHost } from "../src/client/index.mjs";
import { PEER_ORIGIN, PEER_WINDOW } from "../src/protocol.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { PeerLink } from "../src/host/peer.mjs";
import { openWindowSocket, subscriberId } from "../src/host/sockets.mjs";
import { workspace } from "./workspace.mjs";

async function waitUntil(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return true;
    await delay(15);
  }
  return Boolean(await check());
}

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function pkgManifest(name, app = {}) {
  const owner = name.startsWith("@") ? name.split("/")[0].slice(1) : "ann";
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.3.18-beta.3" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      ...app,
    },
  });
}

const PROVIDER_CODE = [
  'import { defineService } from "@fuyu/plugin-base/services";',
  'const pulseV1 = defineService("ann.pulse/v1", { methods: { fire: true }, events: { ping: true, windowPing: true } });',
  "export function apply(ctx) {",
  "  const handle = ctx.services.provide(pulseV1, {",
  "    fire: ({ text, target }) => {",
  '      if (target) handle.emitOwn("ping", { text }, target);',
  '      else handle.emit("ping", { text });',
  "      return { ok: true };",
  "    },",
  "  });",
  "}",
].join("\n");

const LISTENER_CODE = [
  'import { defineService } from "@fuyu/plugin-base/services";',
  'const pulseV1 = defineService("ann.pulse/v1", { methods: { fire: true }, events: { ping: true, windowPing: true } });',
  'export const inject = ["clients", "ann.pulse/v1"];',
  "export function apply(ctx) {",
  "  const heard = [];",
  '  const stop = ctx.services.get(pulseV1).on("ping", (payload) => heard.push(payload.text));',
  "  ctx.effect(() => stop);",
  '  ctx.clients.handle("heard", () => [...heard]);',
  "}",
].join("\n");

test("targeted provider.emit delivers only to targetPlugin across main, worker, restricted peer, and plugin-scoped windows while recording service.on access", async () => {
  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "pulse-core", kind: "essential", root: "pulse-core", host: "index.mjs", provides: ["ann.pulse/v1"] },
        { id: "main-a", kind: "builtin", root: "main-a", host: "index.mjs" },
        { id: "main-b", kind: "builtin", root: "main-b", host: "index.mjs" },
      ],
    }),
    "app/pulse-core/index.mjs": PROVIDER_CODE,
    "app/main-a/index.mjs": LISTENER_CODE,
    "app/main-b/index.mjs": LISTENER_CODE,
    "data/packages/@ann/worker-a/package.json": pkgManifest("@ann/worker-a", { host: "host.mjs", inject: { required: ["clients", "ann.pulse/v1"] } }),
    "data/packages/@ann/worker-a/icon.svg": "<svg/>",
    "data/packages/@ann/worker-a/host.mjs": LISTENER_CODE,
    "data/packages/@ann/worker-b/package.json": pkgManifest("@ann/worker-b", { host: "host.mjs", inject: { required: ["clients", "ann.pulse/v1"] } }),
    "data/packages/@ann/worker-b/icon.svg": "<svg/>",
    "data/packages/@ann/worker-b/host.mjs": LISTENER_CODE,
    "data/packages/@ann/hand-a/package.json": pkgManifest("@ann/hand-a", { host: "host.mjs", inject: { required: ["clients", "ann.pulse/v1"] } }),
    "data/packages/@ann/hand-a/icon.svg": "<svg/>",
    "data/packages/@ann/hand-a/host.mjs": LISTENER_CODE,
    "data/packages/@ann/hand-b/package.json": pkgManifest("@ann/hand-b", { host: "host.mjs", inject: { required: ["clients", "ann.pulse/v1"] } }),
    "data/packages/@ann/hand-b/icon.svg": "<svg/>",
    "data/packages/@ann/hand-b/host.mjs": LISTENER_CODE,
    "data/plugins.yml": [
      '- id: "@ann/worker-a"\n  source: market\n',
      '- id: "@ann/worker-b"\n  source: market\n',
      '- id: "@ann/hand-a"\n  source: manual\n',
      '- id: "@ann/hand-b"\n  source: manual\n',
    ].join(""),
  });
  cleanup.push(space.remove);

  const mainHost = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
    accessSaveMs: 60_000,
  });
  cleanup.push(() => mainHost.stop());
  await mainHost.settle();

  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({ plugins: mainHost.status(), clients: mainHost.clients(), services: mainHost.services() }),
    onSubscriberClose: (subscriber) => mainHost.serviceHub.dropSubscriber(subscriber),
    onPeerClose: (scope) => mainHost.peer?.gone(scope),
    onCall: (method, params, win, plugin, peer) => {
      if (peer) return mainHost.peer.call(method, params, mainHost.serviceHub, peer);
      if (method === "plugin.call") return mainHost.ctx.clients.call(plugin ?? params?.plugin, params?.method, params?.params, win);
      return mainHost.serviceHub.windowCall(method, params, win, plugin);
    },
  });
  cleanup.push(() => server.close());

  mainHost.peer.attach(server, mainHost.restrictedIds, { serviceHub: mainHost.serviceHub });
  mainHost.serviceHub.attachWindows({
    connected: () => [...server.subscribers(), ...(server.peerConnected() ? [PEER_WINDOW] : [])],
    publish: (name, data, options) => server.publish(name, data, options),
  });

  const link = new PeerLink({ port: server.port, token: server.issuePeerToken() });
  cleanup.push(() => link.close());
  await link.open();
  link.setRemoteServices(["ann.pulse/v1"]);
  const restrictedHost = await startHost({ dir: join(space.dir, "data"), tier: "restricted", remote: link, memorySampling: false });
  cleanup.push(() => restrictedHost.stop());
  link.host = restrictedHost;
  await restrictedHost.settle();

  const openWs = (url) => new WebSocket(url, { origin: "tauri://localhost" });
  const mainWinEvents = [];
  const workerAWinEvents = [];
  const workerBWinEvents = [];

  const mainConn = connectHost({
    resolve: async () => ({ port: server.port, token: server.token }),
    window: "desktop",
    open: openWs,
    onEvent: (name, data) => name === "service" && data?.service === "ann.pulse/v1" && mainWinEvents.push(data.data.text),
  });
  cleanup.push(() => mainConn.close());

  const workerAConn = connectHost({
    resolve: async () => ({ port: server.port, token: server.issuePluginToken("@ann/worker-a") }),
    window: "desktop",
    open: openWs,
    onEvent: (name, data) => name === "service" && data?.service === "ann.pulse/v1" && workerAWinEvents.push(data.data.text),
  });
  cleanup.push(() => workerAConn.close());

  const workerBConn = connectHost({
    resolve: async () => ({ port: server.port, token: server.issuePluginToken("@ann/worker-b") }),
    window: "desktop",
    open: openWs,
    onEvent: (name, data) => name === "service" && data?.service === "ann.pulse/v1" && workerBWinEvents.push(data.data.text),
  });
  cleanup.push(() => workerBConn.close());

  const mainAConn = connectHost({
    resolve: async () => ({ port: server.port, token: server.issuePluginToken("main-a") }),
    window: "desktop",
    open: openWs,
    onEvent: () => {},
  });
  cleanup.push(() => mainAConn.close());

  assert.ok(await waitUntil(() => mainConn.state === "open" && mainAConn.state === "open" && workerAConn.state === "open" && workerBConn.state === "open"));
  await mainConn.call("service.on", { service: "ann.pulse/v1", event: "ping" });
  await mainAConn.call("service.on", { service: "ann.pulse/v1", event: "windowPing" });
  await workerAConn.call("service.on", { service: "ann.pulse/v1", event: "ping" });
  await workerBConn.call("service.on", { service: "ann.pulse/v1", event: "ping" });

  assert.ok(
    await waitUntil(async () => {
      if (mainHost.workerPool.workerCount() < 1) return false;
      try {
        await mainHost.ctx.clients.call("main-a", "heard", null, "desktop");
        await mainHost.ctx.clients.call("main-b", "heard", null, "desktop");
        await mainHost.ctx.clients.call("@ann/worker-a", "heard", null, "desktop");
        await mainHost.ctx.clients.call("@ann/worker-b", "heard", null, "desktop");
        await restrictedHost.ctx.clients.call("@ann/hand-a", "heard", null, "desktop");
        await restrictedHost.ctx.clients.call("@ann/hand-b", "heard", null, "desktop");
        const wanted = mainHost.serviceHub.interest.get("service:ann.pulse/v1:ping");
        return Boolean(
          wanted?.has(subscriberId("worker", "@ann/worker-a")) &&
            wanted?.has(subscriberId("worker", "@ann/worker-b")) &&
            wanted?.has(subscriberId(PEER_WINDOW, "@ann/hand-a")) &&
            wanted?.has(subscriberId(PEER_WINDOW, "@ann/hand-b")),
        );
      } catch {
        return false;
      }
    }),
  );

  const fire = (text, target) =>
    mainHost.serviceHub.windowCall("service.call", { service: "ann.pulse/v1", method: "fire", params: { text, target } }, "desktop");

  await fire("for-main-a", "main-a");
  await fire("for-worker-a", "@ann/worker-a");
  await fire("for-hand-a", "@ann/hand-a");
  await fire("broadcast-all", null);
  assert.ok(
    await waitUntil(async () => {
      const handA = await restrictedHost.ctx.clients.call("@ann/hand-a", "heard", null, "desktop");
      const handB = await restrictedHost.ctx.clients.call("@ann/hand-b", "heard", null, "desktop");
      const workerA = await mainHost.ctx.clients.call("@ann/worker-a", "heard", null, "desktop");
      const workerB = await mainHost.ctx.clients.call("@ann/worker-b", "heard", null, "desktop");
      return (
        handA.includes("broadcast-all") &&
        handB.includes("broadcast-all") &&
        workerA.includes("broadcast-all") &&
        workerB.includes("broadcast-all") &&
        mainWinEvents.includes("broadcast-all") &&
        workerAWinEvents.includes("broadcast-all") &&
        workerBWinEvents.includes("broadcast-all")
      );
    }),
  );

  assert.deepEqual(await mainHost.ctx.clients.call("main-a", "heard", null, "desktop"), ["for-main-a", "broadcast-all"]);
  assert.deepEqual(await mainHost.ctx.clients.call("main-b", "heard", null, "desktop"), ["broadcast-all"]);
  assert.deepEqual(await mainHost.ctx.clients.call("@ann/worker-a", "heard", null, "desktop"), ["for-worker-a", "broadcast-all"]);
  assert.deepEqual(await mainHost.ctx.clients.call("@ann/worker-b", "heard", null, "desktop"), ["broadcast-all"]);
  assert.deepEqual(await restrictedHost.ctx.clients.call("@ann/hand-a", "heard", null, "desktop"), ["for-hand-a", "broadcast-all"]);
  assert.deepEqual(await restrictedHost.ctx.clients.call("@ann/hand-b", "heard", null, "desktop"), ["broadcast-all"]);

  assert.deepEqual(mainWinEvents, ["for-main-a", "for-worker-a", "for-hand-a", "broadcast-all"]);
  assert.deepEqual(workerAWinEvents, ["for-worker-a", "broadcast-all"]);
  assert.deepEqual(workerBWinEvents, ["broadcast-all"]);

  const mainAAccessSummary = await mainHost.access("main-a");
  const mainAAccess = mainAAccessSummary.kinds.services.find((s) => s.name === "ann.pulse/v1");
  assert.ok(mainAAccess?.detail.includes("on(ping)"), JSON.stringify(mainAAccessSummary));

  const workerAAccessSummary = await mainHost.access("@ann/worker-a");
  const workerAAccess = workerAAccessSummary.kinds.services.find((s) => s.name === "ann.pulse/v1");
  assert.ok(workerAAccess?.detail.includes("on(ping)"), JSON.stringify(workerAAccessSummary));
});

test("openWindowSocket.publish with peerPlugin isolates isolated.services and isolated.interest without a data.plugin field", async () => {
  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({}),
    onCall: () => null,
  });
  cleanup.push(() => server.close());

  const tokenA = server.issuePeerToken("@ann/iso-a");
  const tokenB = server.issuePeerToken("@ann/iso-b");
  const receivedA = [];
  const receivedB = [];

  const connectPeer = (token, sink) =>
    new Promise((resolve, reject) => {
      const ws = new WebSocket(`ws://127.0.0.1:${server.port}`, { origin: PEER_ORIGIN });
      cleanup.push(() => ws.close());
      ws.on("error", reject);
      ws.on("open", () => ws.send(JSON.stringify({ type: "hello", token, protocol: 1, window: "peer" })));
      ws.on("message", (raw) => {
        const msg = JSON.parse(String(raw));
        if (msg.type === "welcome") resolve(ws);
        else if (msg.type === "event") sink.push({ name: msg.name, data: msg.data });
      });
    });

  await connectPeer(tokenA, receivedA);
  await connectPeer(tokenB, receivedB);

  server.publish("isolated.services", { services: ["timers/v1"] }, { peer: true, peerPlugin: "@ann/iso-a" });
  server.publish("isolated.interest", { service: "ann.s/v1", events: ["tick"] }, { peer: true, peerPlugin: "@ann/iso-a" });
  assert.ok(await waitUntil(() => receivedA.length === 2));

  server.publish("isolated.services", { services: ["sentinel"] }, { peer: true, peerPlugin: "@ann/iso-b" });
  assert.ok(await waitUntil(() => receivedB.length === 1));
  assert.deepEqual(receivedB, [{ name: "isolated.services", data: { services: ["sentinel"] } }]);
  assert.equal(receivedA.length, 2);
});
