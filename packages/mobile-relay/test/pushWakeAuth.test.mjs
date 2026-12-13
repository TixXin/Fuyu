import assert from 'node:assert/strict';
import { createHmac, randomBytes } from 'node:crypto';
import { after, before, test } from 'node:test';
import { createRelayServer } from '../src/relay.mjs';
import { wakeMessage } from '../src/pushGrant.mjs';
import { pushEnv, signedWake, startFakeApns, startPushRelay, testKeys, roomTag, wakeKey } from './pushFakes.mjs';

const keys = testKeys();
let apns;

before(async () => {
  apns = await startFakeApns();
});

after(() => apns.close());

async function grantFor(post, token, room = roomTag(), headers = {}) {
  const key = wakeKey();
  const res = await post('/v1/push/grant', { platform: 'apns', token, wakeKey: key, room }, headers);
  assert.equal(res.status, 200);
  return { key, grant: res.body.grant };
}

test('push routes answer 404 until the operator turns push on, and turning it on without a grant secret fails loudly', async () => {
  const { relay, post } = await startPushRelay({ env: {} });
  try {
    assert.equal((await post('/v1/wake', {})).status, 404);
    assert.equal((await post('/v1/push/grant', {})).status, 404);
    assert.equal(relay.getStats().pushEnabled, false);
  } finally {
    await relay.close();
  }
  const env = pushEnv(keys);
  delete env.FUYU_PUSH_GRANT_SECRET;
  assert.throws(() => createRelayServer({ env, config: { port: 0 } }), (error) => !error.message.includes('BEGIN') && /FUYU_PUSH_GRANT_SECRET/.test(error.message));
});

test('a stranger with the relay address cannot get anything pushed', async () => {
  const { relay, post } = await startPushRelay({ env: pushEnv(keys), apns, config: { accessCode: 'relay-access-for-test' } });
  const code = { 'x-fuyu-access-code': 'relay-access-for-test' };
  try {
    assert.equal((await post('/v1/push/grant', { platform: 'apns', token: 'f'.repeat(64), wakeKey: wakeKey(), room: roomTag() })).status, 401);
    const { key, grant } = await grantFor(post, 'f'.repeat(64), roomTag(), code);
    assert.equal((await post('/v1/wake', signedWake(key, grant))).status, 401);

    const other = await startPushRelay({ env: pushEnv({ ...keys, grantSecret: randomBytes(32).toString('base64url') }), apns });
    const foreign = await grantFor(other.post, 'f'.repeat(64));
    await other.relay.close();

    const tampered = `${grant.slice(0, 20)}${grant[20] === 'A' ? 'B' : 'A'}${grant.slice(21)}`;
    const swapped = signedWake(key, grant);
    const cases = [
      [signedWake(key, `g1.${randomBytes(200).toString('base64url')}`), 'GRANT_INVALID'],
      [signedWake(foreign.key, foreign.grant), 'GRANT_INVALID'],
      [signedWake(key, tampered), 'GRANT_INVALID'],
      [signedWake(wakeKey(), grant), 'BAD_SIGNATURE'],
      [{ ...swapped, envelope: { ...swapped.envelope, c: randomBytes(96).toString('base64url') } }, 'BAD_SIGNATURE'],
      [{ ...swapped, envelope: { ...swapped.envelope, d: 'desk-someone-else' } }, 'BAD_SIGNATURE'],
      [{ ...signedWake(key, grant), kind: 'update' }, 'BAD_SIGNATURE'],
    ];
    for (const [body, expected] of cases) {
      const res = await post('/v1/wake', body, code);
      assert.deepEqual([res.status, res.body.code], [401, expected]);
    }
    assert.equal((await post('/v1/wake', { ...signedWake(key, grant), token: 'g'.repeat(64) }, code)).status, 400);
    assert.equal((await post('/v1/wake', { ...signedWake(key, grant), title: 'Approve rm -rf?' }, code)).status, 400);
    const loose = signedWake(key, grant);
    assert.equal((await post('/v1/wake', { ...loose, envelope: { ...loose.envelope, title: 'Approve rm -rf?' } }, code)).status, 400);
    assert.equal((await post('/v1/wake', JSON.stringify({ pad: 'x'.repeat(9000) }), code)).status, 413);
    assert.equal(apns.received.length, 0);
    assert.equal((await post('/v1/wake', signedWake(key, grant), code)).status, 202);
    assert.equal(apns.received.length, 1);
  } finally {
    await relay.close();
  }
});

test('a captured wake cannot be sent again, and old or future timestamps are refused', async () => {
  const { relay, post } = await startPushRelay({ env: pushEnv(keys), apns });
  try {
    const { key, grant } = await grantFor(post, 'h'.repeat(64));
    const count = apns.received.length;
    const wake = signedWake(key, grant);
    assert.equal((await post('/v1/wake', wake)).status, 202);
    const replay = await post('/v1/wake', wake);
    assert.deepEqual([replay.status, replay.body.code], [409, 'REPLAY']);
    for (const ts of [Date.now() - 6 * 60_000, Date.now() + 6 * 60_000]) {
      const res = await post('/v1/wake', signedWake(key, grant, { ts }));
      assert.deepEqual([res.status, res.body.code], [401, 'STALE']);
    }
    assert.equal(apns.received.length, count + 1);
  } finally {
    await relay.close();
  }
});

test('wakes are capped per phone, per desktop room and per address; failed attempts do not eat a phone\'s budget', async () => {
  const config = { maxPushPerDevicePerWindow: 2, maxPushPerRoomPerWindow: 3, maxWakeRequestsPerWindow: 20 };
  const { relay, post } = await startPushRelay({ env: pushEnv(keys), apns, config });
  try {
    const room = roomTag();
    const phone = await grantFor(post, 'i'.repeat(64), room);
    const again = await grantFor(post, 'i'.repeat(64), room);
    const second = await grantFor(post, 'j'.repeat(64), room);
    for (let i = 0; i < 5; i += 1) {
      assert.equal((await post('/v1/wake', signedWake(wakeKey(), phone.grant))).status, 401);
    }
    assert.equal((await post('/v1/wake', signedWake(phone.key, phone.grant))).status, 202);
    assert.equal((await post('/v1/wake', signedWake(again.key, again.grant))).status, 202);
    const perPhone = await post('/v1/wake', signedWake(phone.key, phone.grant));
    assert.deepEqual([perPhone.status, perPhone.body.code], [429, 'RATE_LIMITED']);
    assert.equal((await post('/v1/wake', signedWake(second.key, second.grant))).status, 202);
    assert.equal((await post('/v1/wake', signedWake(second.key, second.grant))).status, 429);
  } finally {
    await relay.close();
  }

  const tight = await startPushRelay({ env: pushEnv(keys), apns, config: { maxWakeRequestsPerWindow: 2, maxPushGrantsPerWindow: 2 } });
  try {
    const { key, grant } = await grantFor(tight.post, 'k'.repeat(64));
    await grantFor(tight.post, 'l'.repeat(64));
    assert.equal((await tight.post('/v1/push/grant', { platform: 'apns', token: 'm'.repeat(64), wakeKey: wakeKey(), room: roomTag() })).status, 429);
    assert.equal((await tight.post('/v1/wake', signedWake(key, grant))).status, 202);
    assert.equal((await tight.post('/v1/wake', {})).status, 400);
    assert.equal((await tight.post('/v1/wake', signedWake(key, grant))).status, 429);
  } finally {
    await tight.relay.close();
  }
});

test('the wake signature covers every field the gateway acts on', () => {
  const base = { grant: 'g1.x', ts: 1, nonce: 'n'.repeat(16), kind: 'alert', envelope: { v: 1, d: 'desk-0001', n: 'i'.repeat(16), c: 'c'.repeat(24) }, collapseId: 'abcdefgh', ttlSeconds: 60 };
  const mac = (fields) => createHmac('sha256', Buffer.alloc(32)).update(wakeMessage(fields)).digest('base64url');
  const original = mac(base);
  for (const [field, value] of [['grant', 'g1.y'], ['ts', 2], ['nonce', 'm'.repeat(16)], ['kind', 'update'], ['envelope', { ...base.envelope, c: 'd'.repeat(24) }], ['envelope', { ...base.envelope, d: 'desk-0002' }], ['envelope', { ...base.envelope, n: 'j'.repeat(16) }], ['collapseId', 'abcdefgi'], ['ttlSeconds', 61]]) {
    assert.notEqual(mac({ ...base, [field]: value }), original, field);
  }
});
