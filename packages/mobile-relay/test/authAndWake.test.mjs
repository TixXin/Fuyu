import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import test from 'node:test';
import { CLOSE_CODE } from '../src/protocol.mjs';
import { createRelayServer } from '../src/relay.mjs';
import { connectRelayClient } from './wsClient.mjs';

test('accessCode and optional membership auth webhook gate connections and apply tier limits', async () => {
  const authRequests = [];
  const authServer = createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const body = JSON.parse(Buffer.concat(chunks).toString('utf8'));
      authRequests.push({ authHeader: req.headers.authorization, body });
      if (body.token === 'pro_member_token') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            allowed: true,
            tier: 'pro',
            limits: { maxPeersPerRoom: 12, maxFramesPerWindow: 2000, maxBytesPerWindow: 8_388_608 },
          }),
        );
        return;
      }
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ allowed: false, reason: 'subscription expired' }));
    });
  });

  await new Promise((resolve) => authServer.listen(0, '127.0.0.1', resolve));
  const authPort = authServer.address().port;

  const relay = createRelayServer({
    env: {},
    config: {
      port: 0,
      host: '127.0.0.1',
      accessCode: 'private-selfhost-pass',
      authWebhookUrl: `http://127.0.0.1:${authPort}/verify`,
      authWebhookSecret: 'hook-shared-secret',
    },
  });
  const { port } = await relay.listen();

  try {
    assert.equal(relay.getStats().authMode, 'access-code+webhook');

    const wrongCode = await connectRelayClient(port);
    wrongCode.sendJson({
      type: 'join',
      roomId: 'room_auth_test_01',
      deviceId: 'desktop_auth_01',
      role: 'desktop',
      accessCode: 'wrong',
      authToken: 'pro_member_token',
    });
    const wrongCodeErr = await wrongCode.nextMessage();
    const wrongCodeClose = await wrongCode.waitClose();
    assert.equal(wrongCodeErr.body.code, 'AUTH_FAILED');
    assert.equal(wrongCodeClose.code, CLOSE_CODE.UNAUTHORIZED);
    assert.equal(authRequests.length, 0);

    const expired = await connectRelayClient(port);
    expired.sendJson({
      type: 'join',
      roomId: 'room_auth_test_01',
      deviceId: 'desktop_auth_01',
      role: 'desktop',
      accessCode: 'private-selfhost-pass',
      authToken: 'expired_token',
    });
    const expiredErr = await expired.nextMessage();
    const expiredClose = await expired.waitClose();
    assert.equal(expiredErr.body.code, 'AUTH_FAILED');
    assert.equal(expiredClose.code, CLOSE_CODE.FORBIDDEN);

    const valid = await connectRelayClient(port);
    valid.sendJson({
      type: 'join',
      roomId: 'room_auth_test_01',
      deviceId: 'desktop_auth_01',
      role: 'desktop',
      accessCode: 'private-selfhost-pass',
      authToken: 'pro_member_token',
    });
    const joined = await valid.nextMessage();
    assert.equal(joined.body.type, 'joined');
    assert.equal(joined.body.tier, 'pro');
    assert.equal(joined.body.limits.maxFramesPerWindow, 2000);
    assert.equal(joined.body.limits.maxBytesPerWindow, 8_388_608);

    assert.equal(authRequests.length, 2);
    assert.equal(authRequests[1].authHeader, 'Bearer hook-shared-secret');
    assert.equal('roomId' in authRequests[1].body, false);

    valid.close(1000);
    await valid.waitClose();
  } finally {
    await relay.close();
    await new Promise((resolve) => authServer.close(resolve));
  }
});

test('rate limiter enforces frame flood cutoff and per-IP upgrade caps', async () => {
  const relay = createRelayServer({
    env: {},
    config: {
      port: 0,
      host: '127.0.0.1',
      maxUpgradesPerWindow: 2,
      maxFramesPerWindow: 2,
      rateLimitWindowMs: 60_000,
    },
  });
  const { port } = await relay.listen();

  try {
    const c1 = await connectRelayClient(port);
    const c2 = await connectRelayClient(port);
    const c3 = await connectRelayClient(port);
    assert.equal(c1.statusCode, 101);
    assert.equal(c2.statusCode, 101);
    assert.equal(c3.statusCode, 429);

    c1.sendJson({ type: 'join', roomId: 'room_rate_0001', deviceId: 'desktop_rate_01', role: 'desktop' });
    await c1.nextMessage();

    const frame = {
      type: 'cipher',
      iv: randomBytes(12).toString('base64'),
      data: randomBytes(16).toString('base64'),
    };
    c1.sendJson(frame);
    c1.sendJson(frame);
    c1.sendJson(frame);

    const limitErr = await c1.nextMessage();
    const limitClose = await c1.waitClose();
    assert.equal(limitErr.body.code, 'RATE_LIMITED');
    assert.equal(limitClose.code, CLOSE_CODE.RATE_LIMITED);

    c2.destroy();
  } finally {
    await relay.close();
  }
});

test('optional /v1/wake endpoint stays disabled by default and forwards only opaque ciphertext when enabled', async () => {
  const defaultRelay = createRelayServer({ env: {}, config: { port: 0, host: '127.0.0.1' } });
  const defaultAddr = await defaultRelay.listen();
  try {
    const disabledRes = await fetch(`http://127.0.0.1:${defaultAddr.port}/v1/wake`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({}),
    });
    assert.equal(disabledRes.status, 404);
  } finally {
    await defaultRelay.close();
  }

  const forwardedPushes = [];
  const pushServer = createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      forwardedPushes.push({
        authHeader: req.headers.authorization,
        body: JSON.parse(Buffer.concat(chunks).toString('utf8')),
      });
      res.writeHead(202, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ accepted: true }));
    });
  });
  await new Promise((resolve) => pushServer.listen(0, '127.0.0.1', resolve));
  const pushPort = pushServer.address().port;

  const relay = createRelayServer({
    env: {},
    config: {
      port: 0,
      host: '127.0.0.1',
      accessCode: 'wake-access-key',
      pushWebhookUrl: `http://127.0.0.1:${pushPort}/dispatch`,
      pushWebhookSecret: 'push-gateway-secret',
    },
  });
  const { port } = await relay.listen();

  try {
    assert.equal(relay.getStats().pushEnabled, true);

    const unauth = await fetch(`http://127.0.0.1:${port}/v1/wake`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        wakeToken: 'apns_device_token_001',
        platform: 'apns',
        ciphertext: randomBytes(32).toString('base64'),
      }),
    });
    assert.equal(unauth.status, 401);

    const plaintextReject = await fetch(`http://127.0.0.1:${port}/v1/wake`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        'x-fuyu-access-code': 'wake-access-key',
      },
      body: JSON.stringify({
        wakeToken: 'apns_device_token_001',
        platform: 'apns',
        ciphertext: randomBytes(32).toString('base64'),
        title: 'Approve rm -rf?',
      }),
    });
    assert.equal(plaintextReject.status, 400);

    const opaqueCiphertext = randomBytes(48).toString('base64');
    const accepted = await fetch(`http://127.0.0.1:${port}/v1/wake`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        'x-fuyu-access-code': 'wake-access-key',
      },
      body: JSON.stringify({
        wakeToken: 'apns_device_token_001',
        platform: 'apns',
        ciphertext: opaqueCiphertext,
        ttlSeconds: 120,
      }),
    });
    assert.equal(accepted.status, 202);
    assert.equal(forwardedPushes.length, 1);
    assert.equal(forwardedPushes[0].authHeader, 'Bearer push-gateway-secret');
    assert.deepEqual(forwardedPushes[0].body, {
      wakeToken: 'apns_device_token_001',
      platform: 'apns',
      ciphertext: opaqueCiphertext,
      ttlSeconds: 120,
      tier: 'self-hosted',
    });
  } finally {
    await relay.close();
    await new Promise((resolve) => pushServer.close(resolve));
  }
});
