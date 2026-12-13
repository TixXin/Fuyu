import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { pushEnv, roomTag, signedRevoke, signedWake, startFakeApns, startPushRelay, testKeys, wakeKey } from './pushFakes.mjs';

const keys = testKeys();
let apns;
let dir;
let clock = Date.now();

before(async () => {
  apns = await startFakeApns(() => ({ status: 200 }));
  dir = mkdtempSync(join(tmpdir(), 'fuyu-relay-revoked-'));
});

after(async () => {
  await apns.close();
  rmSync(dir, { recursive: true, force: true });
});

function relayWith({ env = {}, config = {}, secret = keys.grantSecret } = {}) {
  return startPushRelay({ env: pushEnv({ ...keys, grantSecret: secret }, env), apns: { production: apns.origin, sandbox: apns.origin }, config, now: () => clock });
}

async function grantFor(post, token) {
  const key = wakeKey();
  const res = await post('/v1/push/grant', { platform: 'apns', token, wakeKey: key, room: roomTag() });
  assert.equal(res.status, 200);
  return { key, grant: res.body.grant };
}

test('a revoked grant stays revoked after the relay restarts when a state file is set, and the file holds no token', async () => {
  const file = join(dir, 'revoked.jsonl');
  const token = 'f'.repeat(64);
  const first = await relayWith({ env: { FUYU_PUSH_REVOKED_FILE: file } });
  let key;
  let grant;
  try {
    ({ key, grant } = await grantFor(first.post, token));
    assert.equal((await first.post('/v1/push/revoke', signedRevoke(key, grant, clock))).status, 200);
    assert.equal((await first.post('/v1/wake', signedWake(key, grant, { ts: clock }))).body.code, 'GRANT_REVOKED');
    assert.equal(first.relay.getStats().push.revokedPersisted, true);
  } finally {
    await first.relay.close();
  }
  const saved = readFileSync(file, 'utf8');
  assert.equal(saved.trim().split('\n').length, 1);
  for (const secret of [token, grant, key, keys.grantSecret]) {
    assert.equal(saved.includes(secret), false);
  }
  if (process.platform !== 'win32') {
    assert.equal(statSync(file).mode & 0o077, 0);
  }

  const second = await relayWith({ env: { FUYU_PUSH_REVOKED_FILE: file } });
  try {
    const res = await second.post('/v1/wake', signedWake(key, grant, { ts: clock }));
    assert.deepEqual([res.status, res.body.code], [410, 'GRANT_REVOKED']);
  } finally {
    await second.relay.close();
  }
});

test('a gone token is remembered across a restart as well', async () => {
  const file = join(dir, 'gone.jsonl');
  const gone = await startFakeApns(() => ({ status: 410, reason: 'Unregistered' }));
  const env = { FUYU_PUSH_REVOKED_FILE: file };
  const make = () => startPushRelay({ env: pushEnv(keys, env), apns: { production: gone.origin, sandbox: gone.origin }, now: () => clock });
  const first = await make();
  let key;
  let grant;
  try {
    ({ key, grant } = await grantFor(first.post, 'a1'.repeat(32)));
    assert.equal((await first.post('/v1/wake', signedWake(key, grant, { ts: clock }))).body.code, 'TOKEN_GONE');
  } finally {
    await first.relay.close();
  }
  const second = await make();
  try {
    const before = gone.received.length;
    assert.equal((await second.post('/v1/wake', signedWake(key, grant, { ts: clock }))).body.code, 'GRANT_REVOKED');
    assert.equal(gone.received.length, before);
  } finally {
    await second.relay.close();
    await gone.close();
  }
});

test('without a state file the list lives in memory only, as before', async () => {
  const first = await relayWith();
  let key;
  let grant;
  try {
    ({ key, grant } = await grantFor(first.post, 'b2'.repeat(32)));
    await first.post('/v1/push/revoke', signedRevoke(key, grant, clock));
    assert.equal(first.relay.getStats().push.revokedPersisted, undefined);
  } finally {
    await first.relay.close();
  }
  const second = await relayWith();
  try {
    assert.equal((await second.post('/v1/wake', signedWake(key, grant, { ts: clock }))).status, 202);
  } finally {
    await second.relay.close();
  }
});

test('expired, garbled and duplicate lines in the state file are dropped and the file is rewritten clean', async () => {
  const file = join(dir, 'messy.jsonl');
  const live = JSON.stringify({ i: 'liveGrantId0001', e: clock + 86_400_000 });
  writeFileSync(file, `${live}\n${live}\n{"i":"oldGrantId00001","e":${clock - 1000}}\nnot json\n{"i":"x","e":1}\n{"i":"../../etc/passwd","e":${clock + 5000}}\n`);
  const { relay } = await relayWith({ env: { FUYU_PUSH_REVOKED_FILE: file } });
  try {
    assert.equal(readFileSync(file, 'utf8'), `${live}\n`);
  } finally {
    await relay.close();
  }
});

test('an unwritable state path does not stop the relay and shows up in health and metrics', async () => {
  const { relay, post } = await relayWith({ env: { FUYU_PUSH_REVOKED_FILE: join(dir, 'missing-parent', '..', 'blocked', 'x') } });
  try {
    writeFileSync(join(dir, 'plain-file'), '');
    assert.equal(relay.getStats().enabled ?? true, true);
    const { key, grant } = await grantFor(post, 'c3'.repeat(32));
    assert.equal((await post('/v1/push/revoke', signedRevoke(key, grant, clock))).status, 200);
  } finally {
    await relay.close();
  }
  const broken = await relayWith({ env: { FUYU_PUSH_REVOKED_FILE: join(dir, 'plain-file', 'inside.jsonl') } });
  try {
    assert.equal(broken.relay.getStats().push.revokedPersisted, false);
    assert.match(broken.relay.renderMetrics(), /fuyu_relay_revoked_store_error_total [1-9]/);
    const { key, grant } = await grantFor(broken.post, 'd4'.repeat(32));
    assert.equal((await broken.post('/v1/push/revoke', signedRevoke(key, grant, clock))).status, 200);
    assert.equal((await broken.post('/v1/wake', signedWake(key, grant, { ts: clock }))).body.code, 'GRANT_REVOKED');
  } finally {
    await broken.relay.close();
  }
});

test('during a secret rotation old grants keep working while new ones are sealed with the new secret', async () => {
  const oldSecret = keys.grantSecret;
  const newSecret = `${oldSecret}-rotated-2`;
  const before = await relayWith({ secret: oldSecret });
  let old;
  try {
    old = await grantFor(before.post, 'e5'.repeat(32));
  } finally {
    await before.relay.close();
  }

  const during = await relayWith({ secret: newSecret, env: { FUYU_PUSH_GRANT_SECRET_PREVIOUS: oldSecret } });
  let fresh;
  try {
    assert.equal(during.relay.getStats().push.rotating, true);
    assert.equal((await during.post('/v1/wake', signedWake(old.key, old.grant, { ts: clock }))).status, 202);
    assert.match(during.relay.renderMetrics(), /fuyu_relay_grant_previous_key_total 1/);
    fresh = await grantFor(during.post, 'f6'.repeat(32));
    assert.equal((await during.post('/v1/wake', signedWake(fresh.key, fresh.grant, { ts: clock }))).status, 202);
    assert.equal((await during.post('/v1/push/revoke', signedRevoke(old.key, old.grant, clock))).status, 200);
    assert.equal((await during.post('/v1/wake', signedWake(old.key, old.grant, { ts: clock }))).body.code, 'GRANT_REVOKED');
  } finally {
    await during.relay.close();
  }

  const after = await relayWith({ secret: newSecret });
  try {
    assert.equal(after.relay.getStats().push.rotating, undefined);
    assert.equal((await after.post('/v1/wake', signedWake(fresh.key, fresh.grant, { ts: clock }))).status, 202);
    const oldRelay = await relayWith({ secret: oldSecret });
    const stale = await grantFor(oldRelay.post, 'a7'.repeat(32));
    await oldRelay.relay.close();
    assert.deepEqual([(await after.post('/v1/wake', signedWake(stale.key, stale.grant, { ts: clock }))).status], [401]);
  } finally {
    await after.relay.close();
  }
});

test('grant secrets can come from a read-only file and the previous one from a second file', async () => {
  const current = join(dir, 'current-secret');
  const previous = join(dir, 'previous-secret');
  writeFileSync(current, `${keys.grantSecret}-file\n`);
  writeFileSync(previous, `${keys.grantSecret}\n`);
  const env = pushEnv(keys);
  delete env.FUYU_PUSH_GRANT_SECRET;
  const { relay } = await startPushRelay({ env: { ...env, FUYU_PUSH_GRANT_SECRET_PATH: current, FUYU_PUSH_GRANT_SECRET_PREVIOUS_PATH: previous }, apns: { production: apns.origin, sandbox: apns.origin }, now: () => clock });
  try {
    assert.equal(relay.getStats().push.rotating, true);
  } finally {
    await relay.close();
  }
  const missing = await startPushRelay({ env: { ...env, FUYU_PUSH_GRANT_SECRET_PATH: current, FUYU_PUSH_GRANT_SECRET_PREVIOUS_PATH: join(dir, 'not-there') }, apns: { production: apns.origin, sandbox: apns.origin }, now: () => clock });
  assert.equal(missing.relay.getStats().push.rotating, undefined);
  await missing.relay.close();
  await assert.rejects(() => relayWith({ env: { FUYU_PUSH_GRANT_SECRET_PREVIOUS: 'short' } }), /at least 32/);
});

test('an official relay also caps pushes per phone per day', async () => {
  const { relay, post } = await relayWith({ config: { official: true, maxPushPerDevicePerDay: 3, maxPushPerDevicePerWindow: 100, maxPushPerRoomPerWindow: 100 } });
  try {
    const { key, grant } = await grantFor(post, 'b8'.repeat(32));
    const codes = [];
    for (let index = 0; index < 5; index += 1) {
      codes.push((await post('/v1/wake', signedWake(key, grant, { ts: clock }))).status);
    }
    assert.deepEqual(codes, [202, 202, 202, 429, 429]);
    const metrics = relay.renderMetrics();
    assert.match(metrics, /fuyu_relay_rejected_total\{reason="push_device_daily"\} 2/);
    assert.match(metrics, /fuyu_relay_push_total\{platform="apns",result="sent"\} 3/);
  } finally {
    await relay.close();
  }
});
