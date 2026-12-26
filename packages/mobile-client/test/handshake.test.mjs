import assert from "node:assert/strict";
import { test } from "node:test";
import { createHello, createIdentity, finishHello, HandshakeError, SecureChannel } from "../src/index.mjs";
import { memoryDesktop, memoryLink } from "./helpers.mjs";

async function pair(gateway, desktop, link, { identity, deviceId = "phone-0001", deviceName = "Pixel", token } = {}) {
  const mobile = identity ?? (await createIdentity());
  const hello = await createHello({ identity: mobile, desktop, deviceId, deviceName, pairingToken: token });
  await link.conn.receive(hello.envelope);
  const reply = link.sent.at(-1);
  const done = await finishHello(hello.state, reply);
  return { mobile, hello, reply, ...done };
}

async function call(link, channel, method, params) {
  await link.conn.receive(await channel.seal({ t: "req", id: 1, m: method, p: params }));
  return channel.open(link.sent.at(-1));
}

test("a one-time pairing token pairs the phone and the encrypted request round-trips", async () => {
  const { gateway, desktop, changes } = await memoryDesktop();
  const link = memoryLink(gateway);
  const { token } = gateway.createPairingToken();
  const { channel, welcome } = await pair(gateway, desktop, link, { token });
  assert.equal(welcome.t, "welcome");
  assert.equal(welcome.desktop.id, "desk-0001");
  assert.ok(channel instanceof SecureChannel);
  assert.equal(changes.at(-1)[0].name, "Pixel");
  const res = await call(link, channel, "echo", { hello: "世界" });
  assert.deepEqual(res, { t: "res", id: 1, ok: true, r: { hello: "世界" } });
  assert.equal(gateway.listDevices()[0].link, "lan");
});

test("the pairing token works once and expires after five minutes", async () => {
  let clock = Date.now();
  const { gateway, desktop } = await memoryDesktop({ now: () => clock });
  const { token } = gateway.createPairingToken();
  await pair(gateway, desktop, memoryLink(gateway, { id: "a" }), { token, deviceId: "phone-aaaa" });
  await assert.rejects(pair(gateway, desktop, memoryLink(gateway, { id: "b" }), { token, deviceId: "phone-bbbb" }), (error) => error instanceof HandshakeError && error.code === "DENIED");
  const late = gateway.createPairingToken();
  clock += 5 * 60 * 1000 + 1;
  await assert.rejects(pair(gateway, desktop, memoryLink(gateway, { id: "c" }), { token: late.token, deviceId: "phone-cccc" }), /pairing-expired/);
  assert.equal(gateway.listDevices().length, 1);
});

test("an unpaired phone is denied and a paired one reconnects without a token", async () => {
  const { gateway, desktop } = await memoryDesktop();
  const stranger = memoryLink(gateway, { id: "x" });
  await assert.rejects(pair(gateway, desktop, stranger), /not-paired/);
  assert.equal(stranger.closed.code, 4403);
  const { token } = gateway.createPairingToken();
  const first = await pair(gateway, desktop, memoryLink(gateway, { id: "p1" }), { token });
  const again = memoryLink(gateway, { id: "p2" });
  const second = await pair(gateway, desktop, again, { identity: first.mobile });
  assert.equal((await call(again, second.channel, "echo", { n: 2 })).r.n, 2);
});

test("a paired phone that reconnects under a new name renames itself on the desktop", async () => {
  const { gateway, desktop, changes } = await memoryDesktop();
  const { token } = gateway.createPairingToken();
  const first = await pair(gateway, desktop, memoryLink(gateway, { id: "r1" }), { token });
  const before = changes.length;
  const same = memoryLink(gateway, { id: "r2" });
  await call(same, (await pair(gateway, desktop, same, { identity: first.mobile })).channel, "echo", { n: 1 });
  assert.equal(changes.length, before);
  const renamed = memoryLink(gateway, { id: "r3" });
  const { channel } = await pair(gateway, desktop, renamed, { identity: first.mobile, deviceName: "Work phone" });
  assert.equal(changes.length, before);
  await call(renamed, channel, "echo", { n: 2 });
  assert.equal(gateway.listDevices()[0].name, "Work phone");
  assert.equal(changes.at(-1)[0].name, "Work phone");
});

test("a replayed hello is refused and a cloned device id without the private key cannot talk", async () => {
  const { gateway, desktop, changes } = await memoryDesktop();
  const { token } = gateway.createPairingToken();
  const link = memoryLink(gateway);
  const first = await pair(gateway, desktop, link, { token });
  const [{ name: pairedName }] = gateway.listDevices();
  const listed = changes.length;
  const replayLink = memoryLink(gateway, { id: "r" });
  await replayLink.conn.receive(first.hello.envelope);
  await assert.rejects(finishHello(first.hello.state, replayLink.sent.at(-1)), /replayed/);
  assert.equal(gateway.stats.replayed, 1);

  const forger = await createIdentity();
  const forged = { publicKey: first.mobile.publicKey, privateJwk: forger.privateJwk, keys: forger.keys };
  const imposterLink = memoryLink(gateway, { id: "imp" });
  const hello = await createHello({ identity: forged, desktop, deviceId: "phone-0001", deviceName: "Fake" });
  await imposterLink.conn.receive(hello.envelope);
  await assert.rejects(finishHello(hello.state, imposterLink.sent.at(-1)), (error) => error.code === "BAD_WELCOME");
  assert.equal(gateway.activeSessions().filter((session) => session.link.id === "imp").length, 0);
  assert.equal(gateway.listDevices()[0].name, pairedName);
  assert.equal(changes.length, listed);
});

async function relayPhone(gateway, desktop, conn, sent, options) {
  const { envelope, state } = await createHello({ desktop, deviceId: "phone-0001", deviceName: "Pixel", ...options });
  await conn.receive({ ...envelope, from: "phone-0001" });
  return { state, reply: sent.at(-1) };
}

const fromPhone = async (channel, message) => ({ ...(await channel.seal(message)), from: "phone-0001" });

test("a phone that is already on the list changes only after it has spoken", async () => {
  const { gateway, desktop, changes } = await memoryDesktop();
  const first = await pair(gateway, desktop, memoryLink(gateway, { id: "k1" }), { token: gateway.createPairingToken().token });
  const before = changes.length;

  const other = await createIdentity();
  const hello = await createHello({ identity: { ...other, publicKey: first.mobile.publicKey }, desktop, deviceId: "phone-0001", deviceName: "Other", pairingToken: gateway.createPairingToken().token });
  await memoryLink(gateway, { id: "k2" }).conn.receive(hello.envelope);
  const fresh = await createIdentity();
  const link = memoryLink(gateway, { id: "k3" });
  const again = await pair(gateway, desktop, link, { identity: fresh, deviceName: "Again", token: gateway.createPairingToken().token });
  assert.equal(changes.length, before);
  assert.equal(gateway.listDevices()[0].publicKey, first.mobile.publicKey);
  assert.equal(gateway.listDevices()[0].name, "Pixel");

  assert.equal((await call(link, again.channel, "echo", { n: 1 })).r.n, 1);
  assert.equal(gateway.listDevices().length, 1);
  assert.equal(gateway.listDevices()[0].publicKey, fresh.publicKey);
  assert.equal(gateway.listDevices()[0].name, "Again");
});

test("a phone removed before it has spoken does not come back by itself", async () => {
  const { gateway, desktop } = await memoryDesktop();
  await pair(gateway, desktop, memoryLink(gateway, { id: "g1" }), { token: gateway.createPairingToken().token });
  const link = memoryLink(gateway, { id: "g2", shared: true });
  const mobile = await createIdentity();
  const { state, reply } = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile, pairingToken: gateway.createPairingToken().token });
  const { channel } = await finishHello(state, reply);
  gateway.revoke("phone-0001");
  await link.conn.receive(await fromPhone(channel, { t: "ready" }));
  assert.deepEqual(gateway.listDevices(), []);
  assert.equal(gateway.activeSessions().length, 0);
});

test("on a shared link the running session stays until the next one has spoken", async () => {
  const { gateway, desktop } = await memoryDesktop();
  const link = memoryLink(gateway, { id: "relay", kind: "relay", shared: true });
  const mobile = await createIdentity();
  const opened = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile, pairingToken: gateway.createPairingToken().token });
  const { channel } = await finishHello(opened.state, opened.reply);
  const ask = async (on, id) => {
    await link.conn.receive(await fromPhone(on, { t: "req", id, m: "echo", p: { id } }));
    return (await on.open(link.sent.at(-1))).r.id;
  };
  assert.equal(await ask(channel, 1), 1);
  const running = gateway.activeSessions()[0];

  const other = await createIdentity();
  await relayPhone(gateway, desktop, link.conn, link.sent, { identity: { ...other, publicKey: mobile.publicKey } });
  assert.equal(gateway.activeSessions()[0], running);
  assert.equal(await ask(channel, 2), 2);

  const next = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile });
  const { channel: newer } = await finishHello(next.state, next.reply);
  const sent = link.sent.length;
  const frames = [await fromPhone(newer, { t: "ready" }), await fromPhone(newer, { t: "req", id: 3, m: "echo", p: { id: 3 } })];
  await Promise.all(frames.map((frame) => link.conn.receive(frame)));
  assert.equal(link.sent.length, sent + 1);
  assert.equal((await newer.open(link.sent.at(-1))).r.id, 3);
  assert.equal(gateway.activeSessions().length, 1);
  assert.notEqual(gateway.activeSessions()[0], running);
  await link.conn.receive(await fromPhone(channel, { t: "req", id: 4, m: "echo", p: { id: 4 } }));
  assert.equal(link.sent.length, sent + 1);
});

test("a phone that reconnects right after joining loses none of the messages it sends together", async () => {
  const { gateway, desktop } = await memoryDesktop();
  const link = memoryLink(gateway, { id: "relay", kind: "relay", shared: true });
  const mobile = await createIdentity();
  const opened = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile, pairingToken: gateway.createPairingToken().token });
  const { channel } = await finishHello(opened.state, opened.reply);
  await link.conn.receive(await fromPhone(channel, { t: "ready" }));
  for (let round = 0; round < 20; round += 1) {
    const next = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile });
    const { channel: newer } = await finishHello(next.state, next.reply);
    const sent = link.sent.length;
    const frames = [await fromPhone(newer, { t: "ready" })];
    for (const id of [1, 2, 3]) frames.push(await fromPhone(newer, { t: "req", id, m: "echo", p: { pad: "x".repeat(id === 1 ? 10 : 20_000) } }));
    await Promise.all(frames.map((frame) => link.conn.receive(frame)));
    assert.equal(link.sent.length, sent + 3, `round ${round}`);
    const again = await relayPhone(gateway, desktop, link.conn, link.sent, { identity: mobile });
    const { channel: idle } = await finishHello(again.state, again.reply);
    await link.conn.receive(await fromPhone(idle, { t: "ready" }));
  }
  assert.equal(gateway.opening.size, 0);
  assert.equal(gateway.arrivals.size, 0);
});

test("a hello for another desktop key or with a stale clock is rejected", async () => {
  const { gateway } = await memoryDesktop();
  const other = await createIdentity();
  const link = memoryLink(gateway);
  const hello = await createHello({ identity: await createIdentity(), desktop: { id: "desk-0001", publicKey: other.publicKey }, deviceId: "phone-0001", deviceName: "x" });
  await link.conn.receive(hello.envelope);
  assert.equal(link.closed.code, 4401);
  const stale = memoryLink(gateway, { id: "s" });
  const old = await createHello({ identity: await createIdentity(), desktop: { id: "desk-0001", publicKey: gateway.identity.publicKey }, deviceId: "phone-0002", deviceName: "x", now: Date.now() - 60 * 60 * 1000 });
  await stale.conn.receive(old.envelope);
  assert.deepEqual(stale.closed, { code: 4401, reason: "STALE" });
});
