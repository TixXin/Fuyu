import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { pushEnv, signedRevoke, signedWake, startFakeApns, startFakeFcm, startPushRelay, testKeys, verifyJwt, roomTag, wakeKey } from './pushFakes.mjs';

const keys = testKeys();
let production;
let sandbox;
let fcm;
let clock = Date.now();
let apnsAnswers = [];
let fcmAnswers = [];

before(async () => {
  production = await startFakeApns((headers, count) => apnsAnswers[count - 1] ?? { status: 200 });
  sandbox = await startFakeApns(() => ({ status: 200 }));
  fcm = await startFakeFcm((count) => fcmAnswers[count - 1] ?? { status: 200, body: { name: 'm' } });
});

after(async () => {
  await production.close();
  await sandbox.close();
  await fcm.close();
});

async function relayWith(config = {}) {
  return startPushRelay({ env: pushEnv(keys), apns: { production: production.origin, sandbox: sandbox.origin }, fcm, config, now: () => clock });
}

async function grantFor(post, platform, token, extra = {}) {
  const key = wakeKey();
  const res = await post('/v1/push/grant', { platform, token, wakeKey: key, room: roomTag(), ...extra });
  assert.equal(res.status, 200);
  assert.match(res.body.grant, /^g1\./);
  assert.equal(res.body.grant.includes(token), false);
  return { key, grant: res.body.grant, expiresAt: res.body.expiresAt };
}

test('an APNs wake reaches Apple as a fixed-text alert with mutable-content and a cached ES256 token', async () => {
  const { relay, post } = await relayWith();
  try {
    const token = 'a'.repeat(64);
    const { key, grant, expiresAt } = await grantFor(post, 'apns', token, { language: 'zh' });
    assert.equal(expiresAt, clock + 30 * 86_400_000);
    const first = signedWake(key, grant, { ts: clock, collapseId: 'cOllApse01' });
    assert.equal((await post('/v1/wake', first)).status, 202);
    assert.equal((await post('/v1/wake', signedWake(key, grant, { ts: clock }))).status, 202);
    assert.equal(production.received.length, 2);
    const [sent, again] = production.received;
    assert.equal(sent.headers[':path'], `/3/device/${token}`);
    assert.equal(sent.headers['apns-topic'], 'com.tixxin.fuyu.mobile');
    assert.equal(sent.headers['apns-push-type'], 'alert');
    assert.equal(sent.headers['apns-priority'], '10');
    assert.equal(sent.headers['apns-collapse-id'], 'cOllApse01');
    assert.equal(Number(sent.headers['apns-expiration']), Math.floor(clock / 1000) + 600);
    assert.deepEqual(sent.body, { aps: { alert: { 'title-loc-key': 'fuyu.push.title', 'loc-key': 'fuyu.push.body' }, 'mutable-content': 1, sound: 'default' }, fuyu: first.envelope });
    const jwt = sent.headers.authorization.replace(/^bearer /, '');
    const decoded = verifyJwt(jwt, keys.apnsPublic, true);
    assert.deepEqual(decoded.header, { alg: 'ES256', kid: 'KEYID12345' });
    assert.deepEqual(decoded.claims, { iss: 'TEAMID1234', iat: Math.floor(clock / 1000) });
    assert.equal(again.headers.authorization, sent.headers.authorization);

    clock += 51 * 60_000;
    assert.equal((await post('/v1/wake', signedWake(key, grant, { ts: clock }))).status, 202);
    assert.notEqual(production.received[2].headers.authorization, sent.headers.authorization);
    assert.equal(sandbox.received.length, 0);
  } finally {
    await relay.close();
  }
});

test('sandbox tokens go to the sandbox host and a closing update replaces the alert quietly', async () => {
  const { relay, post } = await relayWith();
  try {
    const { key, grant } = await grantFor(post, 'apns', 'b'.repeat(64), { environment: 'sandbox', language: 'en' });
    const before = production.received.length;
    assert.equal((await post('/v1/wake', signedWake(key, grant, { ts: clock }))).status, 202);
    assert.equal((await post('/v1/wake', signedWake(key, grant, { ts: clock, kind: 'update' }))).status, 202);
    assert.equal(production.received.length, before);
    const [alert, update] = sandbox.received.slice(-2);
    assert.equal(alert.body.aps.sound, 'default');
    assert.equal(update.headers['apns-push-type'], 'alert');
    assert.equal(update.headers['apns-priority'], '5');
    assert.deepEqual(update.body.aps, { alert: { 'title-loc-key': 'fuyu.push.title', 'loc-key': 'fuyu.push.body' }, 'mutable-content': 1 });
  } finally {
    await relay.close();
  }
});

test('Apple saying the token is gone tells the desktop once and kills the grant', async () => {
  const { relay, post } = await relayWith();
  try {
    const { key, grant } = await grantFor(post, 'apns', 'c'.repeat(64));
    apnsAnswers = [];
    apnsAnswers[production.received.length] = { status: 410, reason: 'Unregistered' };
    const gone = await post('/v1/wake', signedWake(key, grant, { ts: clock }));
    assert.deepEqual([gone.status, gone.body.code], [410, 'TOKEN_GONE']);
    const count = production.received.length;
    const after = await post('/v1/wake', signedWake(key, grant, { ts: clock }));
    assert.deepEqual([after.status, after.body.code], [410, 'GRANT_REVOKED']);
    assert.equal(production.received.length, count);

    apnsAnswers[production.received.length] = { status: 503 };
    const fresh = await grantFor(post, 'apns', 'd'.repeat(64));
    const busy = await post('/v1/wake', signedWake(fresh.key, fresh.grant, { ts: clock }));
    assert.deepEqual([busy.status, busy.body.retryable], [503, true]);
  } finally {
    apnsAnswers = [];
    await relay.close();
  }
});

test('an FCM wake goes out over HTTP v1 with a cached OAuth token, and UNREGISTERED reads as gone', async () => {
  const { relay, post } = await relayWith();
  try {
    const token = 'fcm-token:'.padEnd(150, 'x');
    const { key, grant } = await grantFor(post, 'fcm', token, { language: 'zh' });
    const wake = signedWake(key, grant, { ts: clock, collapseId: 'tag12345' });
    assert.equal((await post('/v1/wake', wake)).status, 202);
    assert.equal((await post('/v1/wake', signedWake(key, grant, { ts: clock, kind: 'update' }))).status, 202);
    assert.equal(fcm.tokens.length, 1);
    const assertion = verifyJwt(fcm.tokens[0].assertion, keys.googlePublic, false);
    assert.equal(fcm.tokens[0].grant_type, 'urn:ietf:params:oauth:grant-type:jwt-bearer');
    assert.equal(assertion.claims.iss, 'push@test.iam.example');
    assert.equal(assertion.claims.scope, 'https://www.googleapis.com/auth/firebase.messaging');
    const [alert, update] = fcm.sends;
    assert.equal(alert.url, '/v1/projects/fuyu-test/messages:send');
    assert.equal(alert.auth, 'Bearer fcm-access-1');
    assert.deepEqual(alert.body.message, { token, android: { priority: 'HIGH', ttl: '600s', collapse_key: 'tag12345' }, data: { fuyu: JSON.stringify(wake.envelope) } });
    assert.equal(alert.body.message.notification, undefined);
    assert.equal(update.body.message.android.priority, 'NORMAL');

    fcmAnswers[fcm.sends.length] = { status: 404, body: { error: { status: 'NOT_FOUND', details: [{ errorCode: 'UNREGISTERED' }] } } };
    const gone = await post('/v1/wake', signedWake(key, grant, { ts: clock }));
    assert.deepEqual([gone.status, gone.body.code], [410, 'TOKEN_GONE']);
  } finally {
    fcmAnswers = [];
    await relay.close();
  }
});

test('a desktop that unpairs a phone revokes its grant so later wakes stop', async () => {
  const { relay, post } = await relayWith();
  try {
    const { key, grant } = await grantFor(post, 'apns', 'e'.repeat(64));
    assert.equal((await post('/v1/push/revoke', signedRevoke(wakeKey(), grant, clock))).status, 401);
    assert.equal((await post('/v1/push/revoke', signedRevoke(key, grant, clock))).status, 200);
    const count = production.received.length;
    const res = await post('/v1/wake', signedWake(key, grant, { ts: clock }));
    assert.deepEqual([res.status, res.body.code], [410, 'GRANT_REVOKED']);
    assert.equal(production.received.length, count);
  } finally {
    await relay.close();
  }
});
