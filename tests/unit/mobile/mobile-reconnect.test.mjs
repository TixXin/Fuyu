import assert from "node:assert/strict";
import { createServer } from "node:net";
import { test } from "node:test";
import { connectDesktopRelay, createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { createRelayServer } from "../../../packages/mobile-relay/src/relay.mjs";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog, watchNetwork, networkTypeOf } = await loadPhone();
const RESUME_BUDGET_MS = 1500;

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function silentPort(t) {
  const sockets = new Set();
  const server = createServer((socket) => {
    sockets.add(socket);
    socket.on("close", () => sockets.delete(socket));
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => {
    for (const socket of sockets) socket.destroy();
    server.close();
  });
  return server.address().port;
}

async function desktopRig(t, { direct = true, lanUrl } = {}) {
  const identity = await createIdentity();
  const desktop = { id: "desk-rig-0001", name: "Rig Mac" };
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: { "desktop.about": () => ({ name: desktop.name, protocol: 1, methods: [] }), echo: (params) => params },
  });
  const relay = createRelayServer({ env: {}, config: { port: 0, host: "127.0.0.1" } });
  const { port: relayPort } = await relay.listen();
  const relayUrl = `ws://127.0.0.1:${relayPort}/ws`;
  const room = "room-rig-000001";

  let server = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1" });
  const directPort = await server.ready;
  const stopDirect = async () => {
    const current = server;
    server = null;
    await current?.close();
  };
  if (!direct) await stopDirect();

  let desktopRelay = null;
  let relayState = "off";
  const joinRelay = async () => {
    desktopRelay = connectDesktopRelay({ gateway, url: relayUrl, room, desktopId: desktop.id, onStatus: (status) => (relayState = status.state) });
    await waitFor(() => relayState === "online");
  };
  const leaveRelay = () => {
    desktopRelay?.close();
    desktopRelay = null;
    relayState = "off";
  };
  await joinRelay();

  const { token, expiresAt } = gateway.createPairingToken();
  const code = encodePairing({
    desktop: { id: desktop.id, publicKey: identity.publicKey, name: desktop.name },
    endpoints: { lan: [lanUrl ?? `ws://127.0.0.1:${directPort}/ws`], relay: { url: relayUrl, room } },
    token,
    expiresAt,
  });

  t.after(async () => {
    leaveRelay();
    await stopDirect();
    await relay.close();
  });
  return { gateway, code, stopDirect, joinRelay, leaveRelay };
}

async function pairedPhone(t, rig, { network = "WIFI" } = {}) {
  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set(network);
  const phone = new Connection();
  await phone.load();
  const stopWatching = watchNetwork((type) => phone.setNetwork(type));
  await sleep(0);
  t.after(() => {
    stopWatching();
    return phone.forget();
  });
  assert.equal(await phone.pair(rig.code), true, `pairing failed: ${phone.snapshot().error}`);
  return phone;
}

function killSocket(phone) {
  const client = phone.rpc;
  assert.ok(client, "the phone is connected");
  client.link.ws.close();
}

async function backFromBackground(phone) {
  phone.setActive(true);
  await waitFor(() => resumeLog.snapshot().length > 0);
  return resumeLog.snapshot().at(-1);
}

test("a phone whose LAN socket died in the background is answering again within 1.5 s of coming back", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig);
  assert.equal(phone.snapshot().link, "lan");

  phone.setActive(false);
  killSocket(phone);
  await waitFor(() => phone.snapshot().state === "offline");
  await sleep(300);
  assert.equal(phone.snapshot().state, "offline", "nothing redials while the app is in the background");

  const sample = await backFromBackground(phone);
  assert.equal(sample.reused, false);
  assert.equal(sample.link, "lan");
  assert.ok(sample.ms !== null && sample.ms < RESUME_BUDGET_MS, `resumed in ${sample.ms} ms`);
  assert.deepEqual(await phone.rpc.request("echo", { after: "resume" }), { after: "resume" });
});

test("with the direct port closed, coming back reaches the desktop through the relay within 1.5 s", async (t) => {
  const rig = await desktopRig(t, { direct: false });
  const phone = await pairedPhone(t, rig);
  assert.equal(phone.snapshot().link, "relay");

  phone.setActive(false);
  killSocket(phone);
  await waitFor(() => phone.snapshot().state === "offline");

  const sample = await backFromBackground(phone);
  assert.equal(sample.link, "relay");
  assert.ok(sample.ms !== null && sample.ms < RESUME_BUDGET_MS, `resumed in ${sample.ms} ms`);
  assert.deepEqual(await phone.rpc.request("echo", { via: "relay" }), { via: "relay" });
});

test("a phone that last came in through the relay tries the relay first, so a LAN address that hangs costs nothing", async (t) => {
  const rig = await desktopRig(t, { lanUrl: `ws://127.0.0.1:${await silentPort(t)}/ws` });
  const phone = await pairedPhone(t, rig);
  assert.equal(phone.snapshot().link, "relay");
  assert.equal(phone.snapshot().paired.lastLink.kind, "relay");

  phone.setActive(false);
  killSocket(phone);
  await waitFor(() => phone.snapshot().state === "offline");

  const sample = await backFromBackground(phone);
  assert.equal(sample.link, "relay");
  assert.ok(sample.ms !== null && sample.ms < 1000, `resumed in ${sample.ms} ms, the hanging LAN address alone would hold it 1500 ms`);
});

test("a short trip to the background keeps the live link instead of dialing again", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig);
  const before = phone.rpc;

  phone.setActive(false);
  const sample = await backFromBackground(phone);
  assert.equal(sample.reused, true);
  assert.ok(sample.ms !== null && sample.ms < RESUME_BUDGET_MS, `checked in ${sample.ms} ms`);
  assert.equal(phone.rpc, before, "the same client is still in use");
});

test("when the desktop turns its direct link off, the phone moves to the relay by itself", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig);
  assert.equal(phone.snapshot().link, "lan");

  const started = Date.now();
  await rig.stopDirect();
  await waitFor(() => phone.snapshot().state === "online" && phone.snapshot().link === "relay");
  const took = Date.now() - started;
  assert.ok(took < 3000, `moved to the relay in ${took} ms`);
  assert.deepEqual(await phone.rpc.request("echo", { moved: true }), { moved: true });
});

test("when the desktop goes away and comes back, the phone reconnects without being touched", async (t) => {
  const rig = await desktopRig(t, { direct: false });
  const phone = await pairedPhone(t, rig);

  const states = [];
  t.after(phone.subscribe(() => states.push(phone.snapshot().state)));
  rig.leaveRelay();
  await waitFor(() => states.includes("offline"));
  await sleep(500);
  assert.notEqual(phone.snapshot().state, "online");

  const back = Date.now();
  await rig.joinRelay();
  await waitFor(() => phone.snapshot().state === "online", 6000);
  const took = Date.now() - back;
  assert.ok(took < RESUME_BUDGET_MS, `back online ${took} ms after the desktop returned`);
  assert.equal(phone.snapshot().link, "relay");
  assert.deepEqual(await phone.rpc.request("echo", { back: true }), { back: true });
});

test("a revoked phone stops dialing instead of retrying forever", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig);
  const dials = [];
  const RealWebSocket = globalThis.WebSocket;
  globalThis.WebSocket = class extends RealWebSocket {
    constructor(url, ...rest) {
      super(url, ...rest);
      dials.push(String(url));
    }
  };
  t.after(() => {
    globalThis.WebSocket = RealWebSocket;
  });

  rig.gateway.revoke(phone.rpc.deviceId);
  await waitFor(() => phone.snapshot().state === "offline" && ["DENIED", "NOT_PAIRED"].includes(phone.snapshot().error));
  const settled = dials.length;
  await sleep(1500);
  assert.equal(dials.length, settled, "no more dials after the desktop said no");
  assert.equal(phone.snapshot().state, "offline");
});

test("the system network types map to the three the ordering knows", () => {
  assert.equal(networkTypeOf({ type: "CELLULAR" }), "cellular");
  assert.equal(networkTypeOf({ type: "WIFI" }), "wifi");
  assert.equal(networkTypeOf({ type: "ETHERNET" }), "wifi");
  for (const type of ["VPN", "NONE", "UNKNOWN", "BLUETOOTH", undefined]) assert.equal(networkTypeOf({ type }), "unknown", String(type));
  assert.equal(networkTypeOf(null), "unknown");
});

test("leaving Wi-Fi for cellular moves a phone off its LAN link to the relay at once", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig);
  assert.equal(phone.snapshot().link, "lan");
  assert.equal(phone.snapshot().paired.lastLink.network, "wifi");

  const started = Date.now();
  phoneNetwork.set("CELLULAR");
  await waitFor(() => phone.snapshot().state === "online" && phone.snapshot().link === "relay");
  const took = Date.now() - started;
  assert.ok(took < RESUME_BUDGET_MS, `on the relay ${took} ms after the switch`);
  assert.deepEqual(phone.snapshot().paired.lastLink, { kind: "relay", url: phone.snapshot().paired.endpoints.relay.url, network: "cellular" });
  assert.deepEqual(await phone.rpc.request("echo", { on: "cellular" }), { on: "cellular" });
});

test("a phone that used the relay on cellular goes back to LAN once it is home on Wi-Fi", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig, { network: "CELLULAR" });
  assert.equal(phone.snapshot().link, "relay");

  phone.setActive(false);
  killSocket(phone);
  await waitFor(() => phone.snapshot().state === "offline");
  phoneNetwork.set("WIFI");
  const sample = await backFromBackground(phone);
  assert.equal(sample.link, "lan");
  assert.equal(phone.snapshot().paired.lastLink.network, "wifi");
});

test("a phone online over the relay moves to the LAN by itself when it joins the desktop's Wi-Fi", async (t) => {
  const rig = await desktopRig(t);
  const phone = await pairedPhone(t, rig, { network: "CELLULAR" });
  assert.equal(phone.snapshot().link, "relay");

  const started = Date.now();
  phoneNetwork.set("WIFI");
  await waitFor(() => phone.snapshot().state === "online" && phone.snapshot().link === "lan");
  const took = Date.now() - started;
  assert.ok(took < RESUME_BUDGET_MS, `on the LAN ${took} ms after joining Wi-Fi`);
  assert.equal(phone.snapshot().paired.lastLink.kind, "lan");
  assert.equal(phone.snapshot().paired.lastLink.network, "wifi");
  assert.deepEqual(await phone.rpc.request("echo", { home: true }), { home: true });
});

test("joining a Wi-Fi where the desktop's LAN address does not answer keeps the relay link up", async (t) => {
  const rig = await desktopRig(t, { lanUrl: `ws://127.0.0.1:${await silentPort(t)}/ws` });
  const phone = await pairedPhone(t, rig, { network: "CELLULAR" });
  assert.equal(phone.snapshot().link, "relay");
  const client = phone.rpc;
  const states = [];
  const stop = phone.subscribe(() => states.push(phone.snapshot().state));
  t.after(stop);

  phoneNetwork.set("WIFI");
  await sleep(2500);
  assert.equal(phone.rpc, client, "still the same relay connection");
  assert.equal(phone.snapshot().link, "relay");
  assert.deepEqual(states.filter((state) => state !== "online"), [], "it never dropped to offline while trying the LAN");
  assert.deepEqual(await phone.rpc.request("echo", { still: "relay" }), { still: "relay" });
});
