import assert from "node:assert/strict";
import { test } from "node:test";
import { createHello, createIdentity, DesktopGateway, finishHello, HandshakeError, MobileClient, pairCheckCode } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { memoryLink, waitFor } from "./helpers.mjs";

const BUSY_MACHINE = { timeoutMs: 10_000 };

async function rig(t, onPairRequest) {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: "desk-req-0001", name: "Mac" }, handlers: { echo: async (params) => params }, onPairRequest });
  const server = startDirectServer({ gateway, desktopId: "desk-req-0001", host: "127.0.0.1" });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: "desk-req-0001", publicKey: identity.publicKey };
  return { gateway, desktop, candidates: [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }] };
}

async function phone(desktop, deviceId = `phone-${Math.random().toString(36).slice(2, 10)}`) {
  return new MobileClient({ identity: await createIdentity(), deviceId, deviceName: "iPhone", desktop });
}

test("a phone found on the LAN pairs once the computer says yes, and both sides show the same check code", async (t) => {
  const asked = [];
  const { gateway, desktop, candidates } = await rig(t, async (request) => {
    asked.push(request);
    return true;
  });
  const client = await phone(desktop);
  t.after(() => client.close());
  const result = await client.connect(candidates, { pairRequest: true });
  assert.equal(result.kind, "lan");
  assert.equal(asked.length, 1);
  assert.equal(asked[0].name, "iPhone");
  assert.equal(asked[0].link, "lan");
  assert.match(asked[0].code, /^\d{6}$/);
  assert.equal(asked[0].code, await pairCheckCode(desktop.publicKey, client.identity.publicKey));
  assert.deepEqual(await client.request("echo", { ok: 1 }), { ok: 1 });
  assert.deepEqual(gateway.listDevices().map((device) => device.id), [client.deviceId]);

  client.close();
  await client.connect(candidates);
  assert.deepEqual(await client.request("echo", { again: 1 }), { again: 1 }, "afterwards it reconnects like any paired phone");
  assert.equal(asked.length, 1);
});

test("when the computer says no the phone is told so and is not paired", async (t) => {
  const { gateway, desktop, candidates } = await rig(t, () => false);
  const client = await phone(desktop);
  await assert.rejects(client.connect(candidates, { pairRequest: true }), (error) => error instanceof HandshakeError && error.code === "DENIED" && error.message === "rejected");
  assert.deepEqual(gateway.listDevices(), []);
});

test("a phone that gives up while the computer is asking cancels the question and is not paired by a late yes", async (t) => {
  let answer;
  let aborted = false;
  const { gateway, desktop, candidates } = await rig(t, (request) => {
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise((resolve) => (answer = resolve));
  });
  const client = await phone(desktop);
  const pending = client.connect(candidates, { pairRequest: true }).catch((error) => error);
  await waitFor(() => answer, BUSY_MACHINE);
  for (const link of gateway.links.values()) link.close(1000, "phone left");
  await waitFor(() => aborted, BUSY_MACHINE);
  answer(true);
  const error = await pending;
  assert.equal(error.code, "CLOSED");
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.deepEqual(gateway.listDevices(), []);
});

test("only one phone can be waiting at a time, a second one hears busy", async (t) => {
  let answer;
  const { desktop, candidates } = await rig(t, () => new Promise((resolve) => (answer = resolve)));
  const first = await phone(desktop);
  const second = await phone(desktop);
  t.after(() => {
    first.close();
    second.close();
  });
  const waiting = first.connect(candidates, { pairRequest: true });
  await waitFor(() => answer, BUSY_MACHINE);
  await assert.rejects(second.connect(candidates, { pairRequest: true }), (error) => error.code === "DENIED" && error.message === "busy");
  answer(true);
  await waiting;
});

test("a request over the relay, a request with no one to ask and a request for a known device id with another key are all refused unasked", async () => {
  let asked = 0;
  const identity = await createIdentity();
  const known = await createIdentity();
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: "desk-req-0002" },
    devices: [{ id: "phone-known-01", name: "Old", publicKey: known.publicKey, pairedAt: 1, lastSeenAt: 1 }],
    onPairRequest: () => {
      asked++;
      return true;
    },
  });
  const desktop = { id: "desk-req-0002", publicKey: identity.publicKey };
  const send = async (link, deviceId) => {
    const hello = await createHello({ identity: await createIdentity(), desktop, deviceId, deviceName: "x", request: true });
    await link.conn.receive({ ...hello.envelope, from: deviceId });
    return finishHello(hello.state, link.sent.at(-1)).catch((error) => error.message);
  };
  assert.equal(await send(memoryLink(gateway, { id: "relay", kind: "relay", shared: true }), "phone-relay-01"), "not-paired");
  assert.equal(await send(memoryLink(gateway, { id: "d2" }), "phone-known-01"), "not-paired");
  assert.equal(asked, 0);

  const silent = new DesktopGateway({ identity, desktop: { id: "desk-req-0002" } });
  assert.equal(await send(memoryLink(silent, { id: "d3" }), "phone-quiet-01"), "not-paired");
});

test("the check code depends on both keys and on their order", async () => {
  const a = (await createIdentity()).publicKey;
  const b = (await createIdentity()).publicKey;
  const c = (await createIdentity()).publicKey;
  assert.equal(await pairCheckCode(a, b), await pairCheckCode(a, b));
  assert.notEqual(await pairCheckCode(a, b), await pairCheckCode(a, c));
  assert.notEqual(await pairCheckCode(a, b), await pairCheckCode(b, a));
});

test("a phone that cancels while the computer is asking stops at once and the question goes away", async (t) => {
  let asked = false;
  let aborted = false;
  const { desktop, candidates } = await rig(t, (request) => {
    asked = true;
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise(() => {});
  });
  const client = await phone(desktop);
  const pending = client.connect(candidates, { pairRequest: true }).catch((error) => error);
  await waitFor(() => asked, BUSY_MACHINE);
  const cancelled = Date.now();
  client.close();
  const error = await pending;
  assert.equal(error.code, "CLOSED");
  assert.ok(Date.now() - cancelled < 2000, "cancelling does not wait out the 75 s request timeout");
  await waitFor(() => aborted, BUSY_MACHINE);
});

test("closing a client while it is still dialing makes the connect fail instead of pairing later", async (t) => {
  const { desktop, candidates } = await rig(t, () => true);
  const client = await phone(desktop);
  const pending = client.connect(candidates, { pairRequest: true }).catch((error) => error);
  client.close();
  assert.equal((await pending).code, "CLOSED");
  assert.equal(client.connected, false);
});

test("a phone that gave up frees the computer for the next request even if the question is never answered", async (t) => {
  const asked = [];
  const { gateway, desktop, candidates } = await rig(t, (request) => {
    asked.push(request.name);
    return new Promise(() => {});
  });
  const first = await phone(desktop);
  const leaving = first.connect(candidates, { pairRequest: true }).catch((error) => error);
  await waitFor(() => asked.length === 1, BUSY_MACHINE);
  first.close();
  await leaving;
  await waitFor(() => gateway.links.size === 0, BUSY_MACHINE);
  const second = await phone(desktop);
  const next = second.connect(candidates, { pairRequest: true }).catch((error) => error);
  await waitFor(() => asked.length === 2, BUSY_MACHINE);
  second.close();
  assert.equal((await next).message === "busy", false, "the second phone was told busy by a request nobody is waiting on");
});

test("a phone that leaves at the instant the computer records it is taken off the list again", async () => {
  const identity = await createIdentity();
  let link;
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: "desk-req-0003" },
    onPairRequest: () => true,
    onDevicesChanged: (list) => {
      if (list.length === 1) link.conn.detach();
    },
  });
  const desktop = { id: "desk-req-0003", publicKey: identity.publicKey };
  link = memoryLink(gateway, { id: "d9" });
  const hello = await createHello({ identity: await createIdentity(), desktop, deviceId: "phone-gone-001", deviceName: "x", request: true });
  await link.conn.receive({ ...hello.envelope, from: "phone-gone-001" });
  assert.deepEqual(gateway.listDevices(), []);
  assert.deepEqual(link.sent, []);
});

test("a phone that drops before the computer gets to ask never raises the question", async () => {
  for (const turns of [0, 1, 2, 3, 5, 8, 12, 20]) {
    const open = [];
    const identity = await createIdentity();
    const gateway = new DesktopGateway({
      identity,
      desktop: { id: "desk-req-0002", name: "Mac" },
      handlers: {},
      onPairRequest: (request) => {
        const entry = { open: true };
        open.push(entry);
        request.signal.addEventListener("abort", () => (entry.open = false));
        return new Promise(() => {});
      },
    });
    const { envelope } = await createHello({ identity: await createIdentity(), deviceId: "phone-drops-1", deviceName: "iPhone", desktop: { id: "desk-req-0002", publicKey: identity.publicKey }, request: true });
    const link = { id: `lan-${turns}`, kind: "lan", shared: false, send() {}, close() {} };
    const wire = gateway.attach(link);
    void wire.receive({ ...envelope, from: "phone-drops-1" });
    for (let turn = 0; turn < turns; turn += 1) await new Promise((resolve) => setImmediate(resolve));
    wire.detach();
    await new Promise((resolve) => setTimeout(resolve, 40));
    assert.deepEqual(open.filter((entry) => entry.open), [], `nothing may stay open when the link drops after ${turns} turns`);
    assert.equal(gateway.pairRequest, null);
    assert.deepEqual(gateway.listDevices(), []);
  }
});
