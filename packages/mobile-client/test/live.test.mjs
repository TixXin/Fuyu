import assert from "node:assert/strict";
import { test } from "node:test";
import { createRelayServer } from "../../mobile-relay/src/relay.mjs";
import { candidatesFor, connectDesktopRelay, createIdentity, decodePairing, encodePairing, HandshakeError, MobileClient } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { memoryDesktop, waitFor } from "./helpers.mjs";

function recordingWebSocket(log) {
  return class extends WebSocket {
    send(data) {
      log.push(String(data));
      super.send(data);
    }
  };
}

async function phone(desktop, WebSocketImpl = WebSocket) {
  const identity = await createIdentity();
  return new MobileClient({ identity, deviceId: `phone-${Math.random().toString(36).slice(2, 10)}`, deviceName: "iPhone", desktop, WebSocketImpl });
}

test("a phone pairs over the direct link, calls the desktop and is cut off when revoked", async (t) => {
  const { gateway, desktop } = await memoryDesktop({ handlers: { "todos.list": async () => ({ todos: [{ title: "ship" }] }) } });
  const server = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1" });
  t.after(() => server.close());
  const port = await server.ready;
  const { token, expiresAt } = gateway.createPairingToken();
  const code = encodePairing({ desktop: { ...desktop, name: "Mac" }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });
  const pairing = decodePairing(code);
  const client = await phone(pairing.desktop);
  const result = await client.connect(candidatesFor(pairing.endpoints), { pairingToken: pairing.token });
  assert.equal(result.kind, "lan");
  assert.deepEqual(await client.request("todos.list"), { todos: [{ title: "ship" }] });
  await assert.rejects(client.request("nope.missing"), (error) => error.code === "UNKNOWN_METHOD");
  await waitFor(() => gateway.listDevices()[0]?.link === "lan");

  const closed = new Promise((resolve) => client.onClose(resolve));
  gateway.revoke(client.deviceId);
  await closed;
  assert.equal(client.connected, false);
  await assert.rejects(client.connect(candidatesFor(pairing.endpoints)), (error) => error instanceof HandshakeError && error.code === "DENIED");
});

test("when the direct addresses are dead the phone reaches the desktop through the blind relay", async (t) => {
  const relay = createRelayServer({ env: {}, config: { port: 0, host: "127.0.0.1" } });
  const { port } = await relay.listen();
  t.after(() => relay.close());
  const { gateway, desktop } = await memoryDesktop({ handlers: { "agents.sessions": async () => ({ sessions: [{ title: "secret-plain-marker" }] }) } });
  const relayUrl = `ws://127.0.0.1:${port}/ws`;
  const statuses = [];
  const desktopRelay = connectDesktopRelay({ gateway, url: relayUrl, room: "room-test-0001", desktopId: desktop.id, onStatus: (status) => statuses.push(status.state) });
  t.after(() => desktopRelay.close());
  await waitFor(() => statuses.includes("online"));

  const { token } = gateway.createPairingToken();
  const wire = [];
  const client = await phone(desktop, recordingWebSocket(wire));
  const candidates = [
    { kind: "lan", url: "ws://127.0.0.1:9/ws" },
    { kind: "tailscale", url: "ws://127.0.0.1:9/ws" },
    { kind: "relay", url: relayUrl, room: "room-test-0001" },
  ];
  const result = await client.connect(candidates, { pairingToken: token });
  assert.equal(result.kind, "relay");
  const reply = await client.request("agents.sessions", { includeSecret: "phone-plain-marker" });
  assert.equal(reply.sessions[0].title, "secret-plain-marker");
  await waitFor(() => gateway.listDevices()[0]?.link === "relay");
  assert.ok(wire.length >= 3);
  assert.ok(wire.every((frame) => !frame.includes("phone-plain-marker") && !frame.includes(token)));

  const events = [];
  client.on("todos.changed", (data) => events.push(data));
  await gateway.emit("todos.changed", { date: "2026-12-10" });
  await waitFor(() => events.length === 1);
  client.close();
});

test("a phone that reaches the relay while the desktop is away finishes the handshake as soon as the desktop joins", async (t) => {
  const relay = createRelayServer({ env: {}, config: { port: 0, host: "127.0.0.1" } });
  const { port } = await relay.listen();
  t.after(() => relay.close());
  const { gateway, desktop } = await memoryDesktop();
  const relayUrl = `ws://127.0.0.1:${port}/ws`;
  const { token } = gateway.createPairingToken();
  const client = await phone(desktop);
  const connecting = client.connect([{ kind: "relay", url: relayUrl, room: "room-test-0002" }], { pairingToken: token });
  await new Promise((resolve) => setTimeout(resolve, 300));

  const statuses = [];
  const joinedAt = Date.now();
  const desktopRelay = connectDesktopRelay({ gateway, url: relayUrl, room: "room-test-0002", desktopId: desktop.id, onStatus: (status) => statuses.push(status.state) });
  t.after(() => desktopRelay.close());
  const result = await connecting;
  const took = Date.now() - joinedAt;
  assert.equal(result.kind, "relay");
  assert.ok(took < 1000, `answered ${took} ms after the desktop joined, the handshake timeout is ${client.handshakeTimeoutMs} ms`);
  assert.deepEqual(await client.request("echo", { hi: 1 }), { hi: 1 });
  client.close();
});

test("stopping the direct server lets go of its port even when the desktop throws while a phone link is being dropped", async (t) => {
  const { gateway, desktop } = await memoryDesktop();
  const server = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1" });
  const port = await server.ready;
  const { token, expiresAt } = gateway.createPairingToken();
  const pairing = decodePairing(encodePairing({ desktop: { ...desktop, name: "Mac" }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt }));
  const client = await phone(pairing.desktop);
  t.after(() => client.close());
  await client.connect(candidatesFor(pairing.endpoints), { pairingToken: pairing.token });
  const realDetach = gateway.detach.bind(gateway);
  gateway.detach = (...args) => {
    realDetach(...args);
    throw new Error("cannot get required service in inactive context");
  };

  const stopped = await Promise.race([server.close().then(() => "closed", () => "closed"), new Promise((resolve) => setTimeout(() => resolve("hung"), 3000))]);
  assert.equal(stopped, "closed");
  const next = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1", port });
  t.after(() => next.close());
  assert.equal(await next.ready, port);
});
