import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { createServiceProxy, createWindowServices } from "@fuyu/plugin-base/client";
import { startHost } from "@fuyu/plugin-base/host";
import { PEER_WINDOW } from "@fuyu/plugin-base/protocol";
import { agentsV1, commandsV1 } from "@fuyu/plugin-services";
import { PeerHub } from "../../../packages/plugin-base/src/host/peer.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { connectedSubscribers } from "../../../packages/plugin-base/src/host/sockets.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

const ENTRY = {
  key: "claudeCode:a1",
  provider: "claudeCode",
  sessionId: "a1",
  title: "Fix the build",
  cwd: "/work",
  phase: "running",
  light: "working",
  updatedAt: 5,
  remoteHost: null,
  listed: true,
  unseen: false,
};

test("island local agents/v1 listeners do not start Rust watching while restricted and window plugins receive live changed events and release on disconnect", async () => {
  let current = { sessions: [ENTRY], others: [] };
  const dir = mkdtempSync(join(tmpdir(), "agents-subscribers-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");

  const rust = fakeRust({
    "agents.sessions": () => current,
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": () => ({ found: false }),
    "agents.remoteHosts": () => ({ hosts: [] }),
    "agents.watch": ({ watching }) => ({ watching }),
    "pluginKernel.syncHotkeys": () => null,
  });
  const mainHost = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc, tier: "main" });
  cleanup.push(() => mainHost.stop());
  await mainHost.settle();

  const clients = [
    { socket: { readyState: 1 }, window: "island", plugin: undefined, peer: false, proxy: null },
  ];

  let restrictedHost = null;
  const peerHub = new PeerHub();
  peerHub.attach(
    {
      peerConnected: () => clients.some((c) => c.peer && c.socket.readyState === 1),
      publish: (name, data) => {
        if (name === "service") restrictedHost?.serviceHub.deliver(data.service, data.event, data.data);
      },
    },
    () => ["desk-pet"],
  );

  mainHost.serviceHub.attachWindows({
    connected: () => connectedSubscribers(clients),
    publish: (name, data) => {
      if (name !== "service") return;
      for (const client of [...clients]) {
        if (client.socket.readyState !== 1) continue;
        if (client.peer) restrictedHost?.serviceHub.deliver(data.service, data.event, data.data);
        else client.proxy?.deliver(data);
      }
    },
  });

  const islandProxy = createServiceProxy(async (method, params) => mainHost.serviceHub.windowCall(method, params, "island"));
  clients[0].proxy = islandProxy;
  islandProxy.update(mainHost.services());

  const islandWindowServices = createWindowServices();
  const islandProvider = islandWindowServices.provide(
    agentsV1,
    {
      sessions: async () => current,
      usage: async () => ({ claude: null, codex: null }),
      focus: async () => ({ found: false }),
      remoteHosts: async () => ({ hosts: [] }),
    },
    { owner: "agents", localEvents: ["changed"] },
  );
  islandWindowServices.attach(islandProxy);

  const islandChanged = [];
  const islandNextWaiting = [];
  const offIslandChanged = islandWindowServices.get(agentsV1).on("changed", (event) => islandChanged.push(event));
  const offIslandNext = islandWindowServices.get(agentsV1).on("nextWaiting", (event) => islandNextWaiting.push(event));

  await sleep(60);
  assert.deepEqual(rust.asked("agents.watch"), []);

  islandProvider.emit("changed", { count: 1, running: 1, waiting: 0, failed: 0 });
  assert.equal(islandChanged.length, 1);

  let commands;
  await mainHost.ctx.plugin({ name: "runner", apply: (ctx) => void (commands = ctx.services.get(commandsV1)) });
  await commands.run({ plugin: "agents", command: "next-waiting" });
  assert.ok(await until(() => islandNextWaiting.length === 1));

  clients.push({ socket: { readyState: 1 }, window: PEER_WINDOW, plugin: undefined, peer: true, proxy: null });
  const remoteLink = {
    remoteService: (name, method, params, caller) =>
      peerHub.call("service.call", { service: name, method, params, plugin: caller?.plugin ?? "desk-pet" }, mainHost.serviceHub),
    listen(name, event, plugin) {
      void peerHub.call("service.on", { service: name, event, plugin }, mainHost.serviceHub);
      return () => void peerHub.call("service.off", { service: name, event, plugin }, mainHost.serviceHub);
    },
  };
  const restrictedDir = mkdtempSync(join(tmpdir(), "agents-restricted-"));
  cleanup.push(() => rmSync(restrictedDir, { recursive: true, force: true }));
  writeFileSync(join(restrictedDir, "plugins.yml"), "[]\n");
  restrictedHost = await startHost({ dir: restrictedDir, tier: "restricted", remote: remoteLink });
  cleanup.push(() => restrictedHost.stop());
  await restrictedHost.settle();

  const petHeard = [];
  await restrictedHost.ctx.plugin({
    name: "desk-pet",
    apply(ctx) {
      ctx.services.get(agentsV1).on("changed", (event) => petHeard.push(event));
    },
  });

  assert.ok(await until(() => rust.asked("agents.watch").at(-1)?.watching === true, 500));

  current = { sessions: [{ ...ENTRY, phase: "waiting", light: "needs" }], others: [] };
  rust.send("agents.changed", {});
  assert.ok(await until(() => petHeard.length === 1, 800));
  assert.deepEqual(petHeard[0], { count: 1, running: 0, waiting: 1, failed: 0 });
  assert.equal(islandChanged.length, 1);

  current = { sessions: [{ ...ENTRY, phase: "failed", light: "failed" }], others: [] };
  rust.send("agents.changed", {});
  assert.ok(await until(() => petHeard.length === 2, 800));
  assert.deepEqual(petHeard[1], { count: 1, running: 0, waiting: 0, failed: 1 });

  const pluginA = createServiceProxy(async (method, params) => mainHost.serviceHub.windowCall(method, params, "island", "pet-widget-a"));
  const pluginB = createServiceProxy(async (method, params) => mainHost.serviceHub.windowCall(method, params, "island", "pet-widget-b"));
  clients.push(
    { socket: { readyState: 1 }, window: "island", plugin: "pet-widget-a", peer: false, proxy: pluginA },
    { socket: { readyState: 1 }, window: "island", plugin: "pet-widget-b", peer: false, proxy: pluginB },
  );
  const widgetBHeard = [];
  const offA = pluginA.get(agentsV1).on("changed", () => {});
  const offB = pluginB.get(agentsV1).on("changed", (event) => widgetBHeard.push(event));
  await sleep(30);
  await offA();

  const peerIdx = clients.findIndex((c) => c.peer);
  clients.splice(peerIdx, 1);
  peerHub.gone();
  await sleep(50);
  assert.equal(rust.asked("agents.watch").at(-1)?.watching, true);

  current = { sessions: [{ ...ENTRY, phase: "completed", light: "done" }], others: [] };
  rust.send("agents.changed", {});
  assert.ok(await until(() => widgetBHeard.length === 1, 800));
  assert.deepEqual(widgetBHeard[0], { count: 1, running: 0, waiting: 0, failed: 0 });

  await offB();
  assert.ok(await until(() => rust.asked("agents.watch").at(-1)?.watching === false, 500));

  await offIslandChanged();
  await offIslandNext();
});
