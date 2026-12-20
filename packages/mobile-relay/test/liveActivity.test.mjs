import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { pushEnv, roomTag, signedWake, startFakeApns, startFakeFcm, startPushRelay, testKeys, wakeKey } from './pushFakes.mjs';

const keys = testKeys();
let production;
let sandbox;
let fcm;
let clock = 1_770_000_000_000;

before(async () => {
  production = await startFakeApns(() => ({ status: 200 }));
  sandbox = await startFakeApns(() => ({ status: 200 }));
  fcm = await startFakeFcm(() => ({ status: 200, body: { name: 'projects/p/messages/1' } }));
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
  return { res, key, grant: res.body?.grant };
}

test('live activity grants are strictly isolated from regular push grants', async () => {
  const { relay, post } = await relayWith();
  try {
    const regular = await grantFor(post, 'apns', 'a'.repeat(64));
    assert.equal(regular.res.status, 200);
    const live = await grantFor(post, 'apns', 'b'.repeat(64), { purpose: 'la' });
    assert.equal(live.res.status, 200);

    const badPurpose = await grantFor(post, 'apns', 'c'.repeat(64), { purpose: 'other' });
    assert.equal(badPurpose.res.status, 400);

    const fcmLive = await grantFor(post, 'fcm', 'd'.repeat(64), { purpose: 'la' });
    assert.equal(fcmLive.res.status, 400);

    const laPayload = {
      kind: 'la-update',
      ts: clock,
      live: { event: 'update', timestamp: Math.floor(clock / 1000), priority: 5, relevanceScore: 80 },
    };
    const regularAsLa = await post('/v1/wake', signedWake(regular.key, regular.grant, laPayload));
    assert.equal(regularAsLa.status, 403);
    assert.equal(regularAsLa.body.code, 'GRANT_PURPOSE_MISMATCH');

    const laAsRegular = await post('/v1/wake', signedWake(live.key, live.grant, { kind: 'alert', ts: clock }));
    assert.equal(laAsRegular.status, 403);
    assert.equal(laAsRegular.body.code, 'GRANT_PURPOSE_MISMATCH');
  } finally {
    await relay.close();
  }
});

test('APNs liveactivity requests set push-type, topic suffix, priority, content-state and optional alert', async () => {
  const { relay, post } = await relayWith();
  try {
    const { key, grant } = await grantFor(post, 'apns', 'e'.repeat(64), { purpose: 'la', environment: 'sandbox', language: 'zh' });
    const tsSec = Math.floor(clock / 1000);
    const updateReq = signedWake(key, grant, {
      kind: 'la-update',
      ts: clock,
      live: { event: 'update', timestamp: tsSec, staleDate: tsSec + 1800, relevanceScore: 90, priority: 10, alert: true },
    });
    const updateRes = await post('/v1/wake', updateReq);
    assert.equal(updateRes.status, 202);
    const sentUpdate = sandbox.received.at(-1);
    assert.equal(sentUpdate.headers['apns-push-type'], 'liveactivity');
    assert.equal(sentUpdate.headers['apns-topic'], 'com.tixxin.fuyu.mobile.push-type.liveactivity');
    assert.equal(sentUpdate.headers['apns-priority'], '10');
    assert.equal(sentUpdate.headers['apns-collapse-id'], undefined);
    assert.deepEqual(sentUpdate.body, {
      aps: {
        timestamp: tsSec,
        event: 'update',
        'content-state': { e: updateReq.envelope },
        'stale-date': tsSec + 1800,
        'relevance-score': 90,
        alert: { 'title-loc-key': 'fuyu.push.title', 'loc-key': 'fuyu.push.body' },
      },
    });

    const endReq = signedWake(key, grant, {
      kind: 'la-end',
      ts: clock + 1000,
      live: { event: 'end', timestamp: tsSec + 1, dismissalDate: tsSec + 601, priority: 10 },
    });
    const endRes = await post('/v1/wake', endReq);
    assert.equal(endRes.status, 202);
    const sentEnd = sandbox.received.at(-1);
    assert.equal(sentEnd.headers['apns-push-type'], 'liveactivity');
    assert.deepEqual(sentEnd.body, {
      aps: {
        timestamp: tsSec + 1,
        event: 'end',
        'content-state': { e: endReq.envelope },
        'dismissal-date': tsSec + 601,
      },
    });
  } finally {
    await relay.close();
  }
});

test('tampering with live metadata invalidates the wake signature and hourly limit blocks floods', async () => {
  const { relay, post } = await relayWith({ maxLivePerDevicePerHour: 2 });
  try {
    const { key, grant } = await grantFor(post, 'apns', 'f'.repeat(64), { purpose: 'la' });
    const tsSec = Math.floor(clock / 1000);
    const signed = signedWake(key, grant, {
      kind: 'la-update',
      ts: clock,
      live: { event: 'update', timestamp: tsSec, priority: 5 },
    });
    const tampered = { ...signed, live: { ...signed.live, priority: 10 } };
    const bad = await post('/v1/wake', tampered);
    assert.equal(bad.status, 401);
    assert.equal(bad.body.code, 'BAD_SIGNATURE');

    assert.equal((await post('/v1/wake', signed)).status, 202);
    assert.equal((await post('/v1/wake', signedWake(key, grant, { kind: 'la-update', ts: clock + 1000, live: { event: 'update', timestamp: tsSec + 1, priority: 5 } }))).status, 202);
    const limited = await post('/v1/wake', signedWake(key, grant, { kind: 'la-update', ts: clock + 2000, live: { event: 'update', timestamp: tsSec + 2, priority: 5 } }));
    assert.equal(limited.status, 429);
    assert.equal(limited.body.code, 'RATE_LIMITED');
  } finally {
    await relay.close();
  }
});

test('FCM live kind uses HIGH priority while update remains NORMAL', async () => {
  const { relay, post } = await relayWith();
  try {
    const { key, grant } = await grantFor(post, 'fcm', 'g'.repeat(64));
    assert.equal((await post('/v1/wake', signedWake(key, grant, { kind: 'update', ts: clock }))).status, 202);
    assert.equal(fcm.sends.at(-1).body.message.android.priority, 'NORMAL');
    assert.equal((await post('/v1/wake', signedWake(key, grant, { kind: 'live', ts: clock + 1000 }))).status, 202);
    assert.equal(fcm.sends.at(-1).body.message.android.priority, 'HIGH');
  } finally {
    await relay.close();
  }
});

test('exhausting live progress quotas never starves approval alerts for FCM or APNs, and APNs rejects regular live kind', async () => {
  const { relay, post } = await relayWith({
    maxPushPerDevicePerWindow: 3,
    maxPushPerRoomPerWindow: 3,
    maxPushPerDevicePerDay: 2,
    maxLivePerDevicePerHour: 3,
  });
  try {
    const fcmGrant = await grantFor(post, 'fcm', 'h'.repeat(64));
    for (let i = 0; i < 3; i += 1) {
      const res = await post('/v1/wake', signedWake(fcmGrant.key, fcmGrant.grant, { kind: 'live', ts: clock + i * 1000 }));
      assert.equal(res.status, 202);
    }
    const capped = await post('/v1/wake', signedWake(fcmGrant.key, fcmGrant.grant, { kind: 'live', ts: clock + 4000 }));
    assert.equal(capped.status, 429);

    const approval1 = await post('/v1/wake', signedWake(fcmGrant.key, fcmGrant.grant, { kind: 'alert', ts: clock + 5000 }));
    const approval2 = await post('/v1/wake', signedWake(fcmGrant.key, fcmGrant.grant, { kind: 'alert', ts: clock + 6000 }));
    assert.equal(approval1.status, 202);
    assert.equal(approval2.status, 202);

    const apnsRegular = await grantFor(post, 'apns', 'i'.repeat(64));
    const apnsLiveRejected = await post('/v1/wake', signedWake(apnsRegular.key, apnsRegular.grant, { kind: 'live', ts: clock + 7000 }));
    assert.equal(apnsLiveRejected.status, 400);
  } finally {
    await relay.close();
  }
});
