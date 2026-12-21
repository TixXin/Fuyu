import assert from "node:assert/strict";
import { test } from "node:test";
import { checkPairCommit, createHello, createIdentity, createPairNonce, DesktopGateway, finishHello, HandshakeError, MobileClient, pairCommit, pairSasCode } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { memoryLink, waitFor } from "./helpers.mjs";

const BUSY_MACHINE = { timeoutMs: 10_000 };
const yes = () => true;

async function rig(t, onPairRequest, extra = {}) {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: "desk-req-0001", name: "Mac" }, handlers: { echo: async (params) => params }, welcome: () => ({ endpoints: { lan: ["ws://192.168.1.9:47821/ws"] } }), onPairRequest, ...extra });
  const server = startDirectServer({ gateway, desktopId: "desk-req-0001", host: "127.0.0.1" });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: "desk-req-0001", publicKey: identity.publicKey };
  return { gateway, desktop, candidates: [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }] };
}

async function phone(desktop, deviceId = `phone-${Math.random().toString(36).slice(2, 10)}`) {
  return new MobileClient({ identity: await createIdentity(), deviceId, deviceName: "iPhone", desktop });
}

test("a phone found on the LAN pairs only after both people confirm the same check code", async (t) => {
  const asked = [];
  const { gateway, desktop, candidates } = await rig(t, async (request) => {
    asked.push(request);
    return true;
  });
  const client = await phone(desktop);
  t.after(() => client.close());
  const shown = [];
  const result = await client.connect(candidates, {
    pairRequest: true,
    confirmCode: async (code) => {
      shown.push(code);
      assert.equal(client.welcome.endpoints, undefined, "no addresses before the pairing is confirmed");
      await assert.rejects(client.request("echo", { early: 1 }), (error) => error.code === "NOT_PAIRED");
      return true;
    },
  });
  assert.equal(result.kind, "lan");
  assert.equal(asked.length, 1);
  assert.equal(asked[0].name, "iPhone");
  assert.equal(asked[0].link, "lan");
  assert.match(asked[0].fingerprint, /^[0-9A-F]{4}(-[0-9A-F]{4}){4}$/);
  assert.match(asked[0].code, /^\d{6}$/);
  assert.deepEqual(shown, [asked[0].code]);
  assert.equal(result.checkCode, asked[0].code);
  assert.deepEqual(result.welcome.endpoints, { lan: ["ws://192.168.1.9:47821/ws"] });
  assert.equal(result.welcome.pair, undefined);
  assert.deepEqual(await client.request("echo", { ok: 1 }), { ok: 1 });
  assert.deepEqual(gateway.listDevices().map((device) => device.id), [client.deviceId]);

  client.close();
  await client.connect(candidates);
  assert.deepEqual(await client.request("echo", { again: 1 }), { again: 1 }, "afterwards it reconnects like any paired phone");
  assert.equal(asked.length, 1);
});

test("a phone that says the codes differ is not paired and the question on the computer goes away", async (t) => {
  let aborted = false;
  const { gateway, desktop, candidates } = await rig(t, (request) => {
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise(() => {});
  });
  const client = await phone(desktop);
  await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: () => false }), (error) => error instanceof HandshakeError && error.message === "cancelled");
  await waitFor(() => aborted && gateway.pairRequest === null, BUSY_MACHINE);
  assert.deepEqual(gateway.listDevices(), []);
});

test("when the computer says no the phone is told so and is not paired", async (t) => {
  const { gateway, desktop, candidates } = await rig(t, () => false);
  const client = await phone(desktop);
  await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: yes }), (error) => error instanceof HandshakeError && error.code === "DENIED" && error.message === "rejected");
  assert.deepEqual(gateway.listDevices(), []);
});

test("a pair request needs a way to confirm the code on the phone", async () => {
  const client = await phone({ id: "desk-req-0001", publicKey: (await createIdentity()).publicKey });
  await assert.rejects(client.connect([], { pairRequest: true }), (error) => error.code === "BAD_OPTIONS");
});

test("a phone that reveals a nonce other than the one it committed to is refused before anyone is asked", async (t) => {
  let asked = 0;
  const { gateway, desktop, candidates } = await rig(t, () => {
    asked++;
    return true;
  });
  const client = await phone(desktop);
  const request = client.request.bind(client);
  client.request = (method, params, options) => request(method, method === "pair.reveal" ? { n: createPairNonce() } : params, options);
  await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: yes }), (error) => error.code === "PAIR_COMMIT");
  assert.equal(asked, 0);
  assert.deepEqual(gateway.listDevices(), []);
  await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
});

test("a computer that reveals a nonce other than the one it committed to is refused by the phone", async (t) => {
  let asked = 0;
  const { gateway, desktop, candidates } = await rig(t, () => {
    asked++;
    return true;
  });
  const reveal = gateway.pairs.reveal.bind(gateway.pairs);
  gateway.pairs.reveal = (pending, ...rest) => {
    pending.nonce = createPairNonce();
    return reveal(pending, ...rest);
  };
  const client = await phone(desktop);
  let shown = 0;
  await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: () => ++shown > 0 }), (error) => error instanceof HandshakeError && error.code === "PAIR_COMMIT");
  assert.equal(shown, 0, "the phone never shows a code it cannot trust");
  await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
  assert.deepEqual(gateway.listDevices(), []);
});

test("a commitment binds one key and one nonce, so neither side can change its choice after seeing the other's", async () => {
  const desktopKey = (await createIdentity()).publicKey;
  const otherKey = (await createIdentity()).publicKey;
  const nonce = createPairNonce();
  const commit = await pairCommit("desktop", desktopKey, nonce);
  assert.equal(await checkPairCommit("desktop", desktopKey, nonce, commit), true);
  assert.equal(await checkPairCommit("desktop", otherKey, nonce, commit), false, "a swapped key fails the commitment");
  assert.equal(await checkPairCommit("desktop", desktopKey, createPairNonce(), commit), false, "a different nonce fails the commitment");
  assert.equal(await checkPairCommit("phone", desktopKey, nonce, commit), false, "a commitment for one role is not valid for the other");
  assert.equal(await checkPairCommit("desktop", desktopKey, "short", commit), false);
  assert.equal(await checkPairCommit("desktop", desktopKey, nonce, "not-a-commit"), false);
});

test("the check code depends on both keys, both nonces and their order", async () => {
  const a = (await createIdentity()).publicKey;
  const b = (await createIdentity()).publicKey;
  const [n1, n2, n3] = [createPairNonce(), createPairNonce(), createPairNonce()];
  const code = (desktopPublicKey, phonePublicKey, phoneNonce, desktopNonce) => pairSasCode({ desktopPublicKey, phonePublicKey, phoneNonce, desktopNonce });
  const base = await code(a, b, n1, n2);
  assert.match(base, /^\d{6}$/);
  assert.equal(await code(a, b, n1, n2), base);
  const variants = [await code(b, a, n1, n2), await code(a, b, n2, n1), await code(a, b, n3, n2), await code(a, b, n1, n3)];
  for (const value of variants) assert.notEqual(value, base);
  const spread = new Set();
  for (let i = 0; i < 40; i += 1) spread.add(await code(a, b, n1, createPairNonce()));
  assert.ok(spread.size >= 38, "a fresh desktop nonce gives a fresh code");
});

test("an outdated phone that asks with the old request is refused with a hint, without asking anyone", async () => {
  let asked = 0;
  const outdated = [];
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: "desk-req-0004" }, onPairRequest: () => ++asked > 0, onOutdatedPairRequest: (request) => outdated.push(request) });
  const desktop = { id: "desk-req-0004", publicKey: identity.publicKey };
  const link = memoryLink(gateway, { id: "old" });
  const hello = await createHello({ identity: await createIdentity(), desktop, deviceId: "phone-old-0001", deviceName: "Old app", request: true });
  await link.conn.receive(hello.envelope);
  await assert.rejects(finishHello(hello.state, link.sent.at(-1)), (error) => error.code === "DENIED" && error.message === "upgrade-required");
  assert.deepEqual(outdated, [{ name: "Old app", link: "lan" }]);
  assert.equal(asked, 0);
  assert.deepEqual(gateway.listDevices(), []);
});

test("a phone that gives up while the computer is asking is not paired by a late yes", async (t) => {
  let answer;
  let aborted = false;
  const { gateway, desktop, candidates } = await rig(t, (request) => {
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise((resolve) => (answer = resolve));
  });
  const client = await phone(desktop);
  const pending = client.connect(candidates, { pairRequest: true, confirmCode: yes }).catch((error) => error);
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
  const waiting = first.connect(candidates, { pairRequest: true, confirmCode: yes });
  await waitFor(() => answer, BUSY_MACHINE);
  await assert.rejects(second.connect(candidates, { pairRequest: true, confirmCode: yes }), (error) => error.code === "DENIED" && error.message === "busy");
  answer(true);
  await waiting;
});

test("a pairing nobody finishes in time is dropped", async (t) => {
  const { gateway, desktop, candidates } = await rig(t, () => new Promise(() => {}), { pairWindowMs: 200 });
  const client = await phone(desktop);
  await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: yes }), (error) => error.code === "DENIED" && error.message === "timeout");
  assert.equal(gateway.pairRequest, null);
  assert.deepEqual(gateway.listDevices(), []);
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
    const phoneIdentity = await createIdentity();
    const hello = await createHello({ identity: phoneIdentity, desktop, deviceId, deviceName: "x", pairCommit: await pairCommit("phone", phoneIdentity.publicKey, createPairNonce()) });
    await link.conn.receive({ ...hello.envelope, from: deviceId });
    return finishHello(hello.state, link.sent.at(-1)).catch((error) => error.message);
  };
  assert.equal(await send(memoryLink(gateway, { id: "relay", kind: "relay", shared: true }), "phone-relay-01"), "pair-closed");
  assert.equal(await send(memoryLink(gateway, { id: "d2" }), "phone-known-01"), "not-paired");
  assert.equal(asked, 0);

  const silent = new DesktopGateway({ identity, desktop: { id: "desk-req-0002" } });
  assert.equal(await send(memoryLink(silent, { id: "d3" }), "phone-quiet-01"), "pair-closed");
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
  const pending = client.connect(candidates, { pairRequest: true, confirmCode: yes }).catch((error) => error);
  await waitFor(() => asked, BUSY_MACHINE);
  const cancelled = Date.now();
  client.close();
  const error = await pending;
  assert.equal(error.code, "CLOSED");
  assert.ok(Date.now() - cancelled < 2000, "cancelling does not wait out the request timeout");
  await waitFor(() => aborted, BUSY_MACHINE);
});

test("closing a client while it is still dialing makes the connect fail instead of pairing later", async (t) => {
  const { desktop, candidates } = await rig(t, () => true);
  const client = await phone(desktop);
  const pending = client.connect(candidates, { pairRequest: true, confirmCode: yes }).catch((error) => error);
  client.close();
  assert.equal((await pending).code, "CLOSED");
  assert.equal(client.connected, false);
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
  const phoneIdentity = await createIdentity();
  const nonce = createPairNonce();
  const hello = await createHello({ identity: phoneIdentity, desktop, deviceId: "phone-gone-001", deviceName: "x", pairCommit: await pairCommit("phone", phoneIdentity.publicKey, nonce) });
  await link.conn.receive(hello.envelope);
  const { channel } = await finishHello(hello.state, link.sent.at(-1));
  await link.conn.receive(await channel.seal({ t: "req", id: 1, m: "pair.reveal", p: { n: nonce } }));
  await waitFor(() => link.sent.length >= 2, BUSY_MACHINE);
  await link.conn.receive(await channel.seal({ t: "req", id: 2, m: "pair.confirm", p: {} }));
  await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.deepEqual(gateway.listDevices(), []);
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
    const phoneIdentity = await createIdentity();
    const { envelope } = await createHello({ identity: phoneIdentity, deviceId: "phone-drops-1", deviceName: "iPhone", desktop: { id: "desk-req-0002", publicKey: identity.publicKey }, pairCommit: await pairCommit("phone", phoneIdentity.publicKey, createPairNonce()) });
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

test("a pairing still waiting for confirmation never becomes a paired session when the same device id pairs by code", async (t) => {
  let prompts = 0;
  const { gateway, desktop, candidates } = await rig(t, () => {
    prompts++;
    return new Promise(() => {});
  });
  gateway.handlers.echo = async (params, ctx) => ({ ...params, as: ctx.deviceId });
  const squatter = await phone(desktop, "victim-phone-0001");
  let waiting;
  const shown = new Promise((resolve) => (waiting = resolve));
  const squatting = squatter.connect(candidates, { pairRequest: true, confirmCode: () => (waiting(), new Promise(() => {})) }).catch((error) => error);
  await shown;
  await assert.rejects(squatter.request("echo", { x: 1 }), (error) => error.code === "NOT_PAIRED");
  const { token } = gateway.createPairingToken();
  const victim = await phone(desktop, "victim-phone-0001");
  t.after(() => victim.close());
  await victim.connect(candidates, { pairingToken: token });
  await assert.rejects(squatter.request("echo", { x: 2 }));
  assert.equal((await squatting).code, "CLOSED");
  assert.deepEqual(await victim.request("echo", { x: 3 }), { x: 3, as: "victim-phone-0001" });
  assert.equal(gateway.activeSessions().length, 1);
  assert.equal(gateway.pairRequest, null);
  assert.equal(prompts, 1);
});

test("a session keeps working only while its key is still the paired one", async (t) => {
  const { gateway, desktop, candidates } = await rig(t, () => true);
  const first = await phone(desktop, "phone-same-id-01");
  t.after(() => first.close());
  await first.connect(candidates, { pairingToken: gateway.createPairingToken().token });
  assert.deepEqual(await first.request("echo", { a: 1 }), { a: 1 });
  const second = await phone(desktop, "phone-same-id-01");
  t.after(() => second.close());
  await second.connect(candidates, { pairingToken: gateway.createPairingToken().token });
  await assert.rejects(first.request("echo", { a: 2 }), "the old key's session is dropped once the id is paired to another key");
  assert.deepEqual(await second.request("echo", { b: 1 }), { b: 1 });
});

test("a pairing that ends after the code was revealed counts as a failure for that source", async (t) => {
  let prompts = 0;
  const { desktop, candidates } = await rig(t, () => {
    prompts++;
    return new Promise(() => {});
  });
  const quitter = await phone(desktop, "phone-quitter-01");
  await assert.rejects(quitter.connect(candidates, { pairRequest: true, confirmCode: () => (quitter.close(), new Promise(() => {})) }));
  await waitFor(() => prompts === 1, BUSY_MACHINE);
  await new Promise((resolve) => setTimeout(resolve, 50));
  const again = await phone(desktop, "phone-quitter-01");
  await assert.rejects(again.connect(candidates, { pairRequest: true, confirmCode: yes }), (error) => error.code === "DENIED" && error.message === "rate-limited");
  assert.equal(prompts, 1, "the retry is turned away with rate-limited before a new code is drawn");
});

test("a request that never reveals its nonce gives the slot back quickly and counts as a failure", async (t) => {
  const { gateway, desktop } = await rig(t, () => true, { pairBackoffMs: [60_000] });
  gateway.pairs.revealWindowMs = 100;
  const link = memoryLink(gateway, { id: "squat" });
  const squatter = await createIdentity();
  const hello = await createHello({ identity: squatter, desktop, deviceId: "phone-squat-001", deviceName: "x", pairCommit: await pairCommit("phone", squatter.publicKey, createPairNonce()) });
  await link.conn.receive(hello.envelope);
  assert.ok(gateway.pairRequest);
  await waitFor(() => link.closed, BUSY_MACHINE);
  assert.equal(link.closed.reason, "timeout");
  assert.equal(gateway.pairRequest, null);
  const retry = await createHello({ identity: squatter, desktop, deviceId: "phone-squat-001", deviceName: "x", pairCommit: await pairCommit("phone", squatter.publicKey, createPairNonce()) });
  const relink = memoryLink(gateway, { id: "squat-2" });
  await relink.conn.receive(retry.envelope);
  await assert.rejects(finishHello(retry.state, relink.sent.at(-1)), (error) => error.message === "rate-limited");
});

test("LAN pair requests stop for everyone once too many codes were drawn, whatever the source", async (t) => {
  let prompts = 0;
  const { desktop, candidates } = await rig(t, () => {
    prompts++;
    return false;
  }, { pairBackoffMs: [0] });
  const draws = [];
  for (let i = 0; i < 6; i += 1) {
    const client = await phone(desktop, `phone-rotating-${i}`);
    draws.push(await client.connect(candidates, { pairRequest: true, confirmCode: yes }).then(() => "paired", (error) => error.message));
  }
  assert.deepEqual(draws, ["rejected", "rejected", "rejected", "rejected", "rejected", "rate-limited"]);
  assert.equal(prompts, 5);
});
