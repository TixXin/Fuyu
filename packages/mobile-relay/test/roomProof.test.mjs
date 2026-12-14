import assert from 'node:assert/strict';
import test from 'node:test';
import { CLOSE_CODE } from '../src/protocol.mjs';
import { createRelayServer } from '../src/relay.mjs';
import { connectRelayClient } from './wsClient.mjs';

const OFFICIAL_ENV = { FUYU_RELAY_MODE: 'official' };

async function sendJoin(port, payload) {
  const client = await connectRelayClient(port);
  client.sendJson({ type: 'join', ...payload });
  client.first = await client.nextMessage();
  return client;
}

test('S-06.1: role mobile can never evict an active desktop sharing the same deviceId', async () => {
  const relay = createRelayServer({
    env: {},
    config: { port: 0, host: '127.0.0.1', metricsPort: 0 },
  });
  const { port } = await relay.listen();
  const clients = [];
  try {
    const desktop = await sendJoin(port, {
      roomId: 'room_role_guard_01',
      deviceId: 'desk_shared_id_01',
      role: 'desktop',
    });
    clients.push(desktop);
    assert.equal(desktop.first.body.type, 'joined');

    const attacker = await sendJoin(port, {
      roomId: 'room_role_guard_01',
      deviceId: 'desk_shared_id_01',
      role: 'mobile',
    });
    clients.push(attacker);
    assert.equal(attacker.first.body.type, 'error');
    assert.equal(attacker.first.body.code, 'ROLE_CONFLICT');
    const attackerClosed = await attacker.waitClose();
    assert.equal(attackerClosed.code, CLOSE_CODE.CONFLICT);

    const phone = await sendJoin(port, {
      roomId: 'room_role_guard_01',
      deviceId: 'phone_legit_0001',
      role: 'mobile',
    });
    clients.push(phone);
    assert.equal(phone.first.body.type, 'joined');
    const desktopNotice = await desktop.nextMessage();
    assert.equal(desktopNotice.body.type, 'peer-joined');
    assert.equal(desktopNotice.body.deviceId, 'phone_legit_0001');
  } finally {
    clients.forEach((c) => c.destroy?.());
    await relay.close();
  }
});

test('S-06.2: stateless r2- room ownership proof, anti-replay, official requirement, and self-hosted legacy compatibility', async () => {
  const clientPkg = await import('../../mobile-client/src/index.mjs');
  assert.equal(typeof clientPkg.createRoomSecret, 'function');
  assert.equal(typeof clientPkg.deriveRoomId, 'function');
  assert.equal(typeof clientPkg.createRoomProof, 'function');

  let clock = Date.now();
  const officialRelay = createRelayServer({
    env: OFFICIAL_ENV,
    config: { port: 0, host: '127.0.0.1', metricsPort: 0 },
    now: () => clock,
  });
  const selfHostedRelay = createRelayServer({
    env: {},
    config: { port: 0, host: '127.0.0.1', metricsPort: 0 },
    now: () => clock,
  });
  const { port: officialPort } = await officialRelay.listen();
  const { port: selfPort } = await selfHostedRelay.listen();
  const clients = [];

  try {
    const legacyOnOfficial = await sendJoin(officialPort, {
      roomId: 'room_legacy_official_1',
      deviceId: 'desk_official_01',
      role: 'desktop',
    });
    clients.push(legacyOnOfficial);
    assert.equal(legacyOnOfficial.first.body.code, 'ROOM_PROOF_REQUIRED');

    const legacyOnSelfHost = await sendJoin(selfPort, {
      roomId: 'room_legacy_selfhost_1',
      deviceId: 'desk_selfhost_01',
      role: 'desktop',
    });
    clients.push(legacyOnSelfHost);
    assert.equal(legacyOnSelfHost.first.body.type, 'joined');

    const secretA = await clientPkg.createRoomSecret();
    const roomA = await clientPkg.deriveRoomId(secretA);
    assert.ok(roomA.startsWith('r2-'));
    const secretB = await clientPkg.createRoomSecret();

    const missingProofOnSelfHost = await sendJoin(selfPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
    });
    clients.push(missingProofOnSelfHost);
    assert.equal(missingProofOnSelfHost.first.body.code, 'ROOM_PROOF_REQUIRED');

    const wrongKeyProof = await clientPkg.createRoomProof({
      roomSecret: secretB,
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      now: clock,
    });
    const wrongKey = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
      roomProof: wrongKeyProof,
    });
    clients.push(wrongKey);
    assert.equal(wrongKey.first.body.code, 'ROOM_PROOF_INVALID');

    const staleProof = await clientPkg.createRoomProof({
      roomSecret: secretA,
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      now: clock - 6 * 60_000,
    });
    const stale = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
      roomProof: staleProof,
    });
    clients.push(stale);
    assert.equal(stale.first.body.code, 'ROOM_PROOF_INVALID');

    const squatterMobile = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'mobile',
    });
    clients.push(squatterMobile);
    assert.equal(squatterMobile.first.body.type, 'joined');

    const validProof1 = await clientPkg.createRoomProof({
      roomSecret: secretA,
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      now: clock,
    });
    const tamperedDevice = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_other_id_01',
      role: 'desktop',
      roomProof: validProof1,
    });
    clients.push(tamperedDevice);
    assert.equal(tamperedDevice.first.body.code, 'ROOM_PROOF_INVALID');

    const realDesktop1 = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
      roomProof: validProof1,
    });
    clients.push(realDesktop1);
    assert.equal(realDesktop1.first.body.type, 'joined');
    assert.equal((await squatterMobile.waitClose()).code, CLOSE_CODE.CONFLICT);

    const replayed = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
      roomProof: validProof1,
    });
    clients.push(replayed);
    assert.equal(replayed.first.body.code, 'ROOM_PROOF_INVALID');

    const validProof2 = await clientPkg.createRoomProof({
      roomSecret: secretA,
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      now: clock,
    });
    const realDesktop2 = await sendJoin(officialPort, {
      roomId: roomA,
      deviceId: 'desk_proved_0001',
      role: 'desktop',
      roomProof: validProof2,
    });
    clients.push(realDesktop2);
    assert.equal(realDesktop2.first.body.type, 'joined');
    assert.equal((await realDesktop1.waitClose()).code, CLOSE_CODE.CONFLICT);
  } finally {
    clients.forEach((c) => c.destroy?.());
    await officialRelay.close();
    await selfHostedRelay.close();
  }
});
