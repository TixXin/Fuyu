import assert from 'node:assert/strict';
import test from 'node:test';
import { loadConfig, OFFICIAL_DEFAULTS } from '../src/config.mjs';
import { canonicalIp, resolveClientIp } from '../src/http.mjs';
import { CLOSE_CODE } from '../src/protocol.mjs';
import { createRelayServer } from '../src/relay.mjs';
import { createNodeRoomCredentials } from '../src/roomProof.mjs';
import { connectRelayClient } from './wsClient.mjs';

const OFFICIAL_ENV = { FUYU_RELAY_MODE: 'official' };

async function start(config = {}, env = OFFICIAL_ENV) {
  const relay = createRelayServer({ env, config: { port: 0, host: '127.0.0.1', metricsPort: 0, ...config } });
  const { port } = await relay.listen();
  return { relay, port };
}

const ROOMS = new Map();

function provedRoom(key) {
  let creds = ROOMS.get(key);
  if (!creds) {
    creds = createNodeRoomCredentials();
    ROOMS.set(key, creds);
  }
  return creds;
}

async function join(port, roomKey, deviceId, role = 'mobile', headers = {}, extra = {}) {
  const client = await connectRelayClient(port, '/ws', headers);
  if (client.statusCode !== 101) {
    return client;
  }
  const creds = roomKey.startsWith('r2-') ? null : provedRoom(roomKey);
  const roomId = creds ? creds.roomId : roomKey;
  const roomProof = role === 'desktop' && creds && !('roomProof' in extra) ? creds.signProof(deviceId) : undefined;
  client.sendJson({ type: 'join', roomId, deviceId, role, ...(roomProof ? { roomProof } : {}), ...extra });
  client.first = await client.nextMessage();
  return client;
}

test('self-hosting keeps every default it had before the official mode existed', () => {
  const config = loadConfig({});
  assert.equal(config.official, false);
  assert.deepEqual(
    [config.maxConnections, config.maxConnectionsPerDevice, config.maxRooms, config.maxPeersPerRoom, config.maxConnectionsPerIp, config.maxUpgradesPerWindow, config.roomIdleMs, config.proxyHops, config.metricsPort],
    [0, 0, 1000, 8, 32, 60, 0, 0, 0],
  );
  assert.deepEqual(
    [config.maxWakeRequestsPerWindow, config.maxPushGrantsPerWindow, config.maxPushPerDevicePerWindow, config.maxPushPerRoomPerWindow, config.maxPushPerDevicePerDay, config.pushRevokedFile],
    [30, 30, 30, 120, 0, ''],
  );
  assert.deepEqual([config.maxFramesPerWindow, config.maxBytesPerWindow, config.maxFrameBytes, config.trustProxy], [600, 4_194_304, 262_144, false]);
});

test('the official mode swaps in its own numbers and every one can still be overridden', () => {
  const config = loadConfig(OFFICIAL_ENV);
  assert.equal(config.official, true);
  for (const [key, value] of Object.entries(OFFICIAL_DEFAULTS)) {
    assert.equal(config[key], value, key);
  }
  const tuned = loadConfig({ ...OFFICIAL_ENV, FUYU_RELAY_MAX_CONNECTIONS: '100', FUYU_RELAY_ROOM_IDLE_MS: '0', FUYU_RELAY_METRICS_PORT: '0' });
  assert.deepEqual([tuned.maxConnections, tuned.roomIdleMs, tuned.metricsPort], [100, 0, 0]);
  assert.equal(loadConfig({ FUYU_RELAY_MODE: 'selfhost' }).official, false);
});

function fakeReq(remote, forwarded) {
  return { socket: { remoteAddress: remote }, headers: forwarded === undefined ? {} : { 'x-forwarded-for': forwarded } };
}

test('a client cannot pick its own address by sending X-Forwarded-For', () => {
  const official = { official: true, proxyHops: 1, trustedProxies: ['127.0.0.0/8', '10.0.0.0/8', '::1'] };
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '6.6.6.6, 203.0.113.9'), true, official), '203.0.113.9');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '203.0.113.9'), true, official), '203.0.113.9');
  assert.equal(resolveClientIp(fakeReq('::ffff:10.0.0.5', '6.6.6.6, 203.0.113.9'), true, official), '203.0.113.9');
  assert.equal(resolveClientIp(fakeReq('198.51.100.7', '6.6.6.6'), true, official), '198.51.100.7');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', 'not-an-address'), true, official), '10.0.0.5');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', undefined), true, official), '10.0.0.5');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '6.6.6.6'), false, official), '10.0.0.5');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '6.6.6.6, 203.0.113.9'), true, { ...official, proxyHops: 2 }), '6.6.6.6');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '203.0.113.9'), true, { ...official, proxyHops: 2 }), '10.0.0.5');
});

test('one IPv6 household counts as one address and mapped IPv4 reads as IPv4', () => {
  assert.equal(canonicalIp('2001:db8:1:2:aaaa:bbbb:cccc:dddd'), canonicalIp('2001:db8:1:2::1'));
  assert.notEqual(canonicalIp('2001:db8:1:3::1'), canonicalIp('2001:db8:1:2::1'));
  assert.equal(canonicalIp('::ffff:203.0.113.9'), '203.0.113.9');
  assert.equal(canonicalIp('garbage'), '');
  assert.equal(resolveClientIp(fakeReq('::ffff:203.0.113.9'), false, { official: true }), '203.0.113.9');
});

test('without the official mode the proxy header is read exactly as before', () => {
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '6.6.6.6, 203.0.113.9'), true), '6.6.6.6');
  assert.equal(resolveClientIp(fakeReq('10.0.0.5', '6.6.6.6'), false), '10.0.0.5');
});

test('the per-address connection cap follows the real address behind a proxy, not the spoofed one', async () => {
  const { relay, port } = await start({ trustProxy: true, trustedProxies: ['127.0.0.0/8'], maxConnectionsPerIp: 2 });
  const clients = [];
  try {
    clients.push(await join(port, 'room_ip_cap_0001', 'dev_ip_cap_0001', 'desktop', { 'X-Forwarded-For': '9.9.9.9, 203.0.113.1' }));
    clients.push(await join(port, 'room_ip_cap_0001', 'dev_ip_cap_0002', 'mobile', { 'X-Forwarded-For': '8.8.8.8, 203.0.113.1' }));
    const third = await join(port, 'room_ip_cap_0002', 'dev_ip_cap_0003', 'mobile', { 'X-Forwarded-For': '7.7.7.7, 203.0.113.1' });
    clients.push(third);
    assert.equal(third.statusCode, 101);
    assert.equal(third.first.body.code, 'IP_LIMIT');
    assert.equal((await third.waitClose()).code, CLOSE_CODE.CAPACITY_EXCEEDED);
    const other = await join(port, 'room_ip_cap_0003', 'dev_ip_cap_0004', 'mobile', { 'X-Forwarded-For': '1.1.1.1, 203.0.113.2' });
    clients.push(other);
    assert.equal(other.first.body.type, 'joined');
    assert.match(relay.renderMetrics(), /fuyu_relay_rejected_total\{reason="ip_connections"\} 1/);
  } finally {
    clients.forEach((client) => client.destroy?.());
    await relay.close();
  }
});

test('a full relay answers new phones with RELAY_BUSY and leaves the people already connected alone', async () => {
  const { relay, port } = await start({ maxConnections: 2 });
  try {
    const desktop = await join(port, 'room_busy_0001', 'dev_busy_0001', 'desktop');
    const phone = await join(port, 'room_busy_0001', 'dev_busy_0002', 'mobile');
    assert.equal(desktop.first.body.type, 'joined');
    const late = await join(port, 'room_busy_0002', 'dev_busy_0003', 'mobile');
    assert.equal(late.statusCode, 101);
    assert.equal(late.first.body.code, 'RELAY_BUSY');
    assert.equal((await late.waitClose()).code, CLOSE_CODE.CAPACITY_EXCEEDED);
    assert.equal(relay.getStats().connections, 2);

    await desktop.nextMessage();
    phone.sendJson({ type: 'cipher', iv: 'aXZpdml2aXZpdg==', data: 'aGVsbG8=' });
    const got = await desktop.nextMessage();
    assert.equal(got.body.type, 'cipher');
    assert.match(relay.renderMetrics(), /fuyu_relay_rejected_total\{reason="busy"\} 1/);

    phone.destroy();
    await new Promise((resolve) => setTimeout(resolve, 100));
    const retry = await join(port, 'room_busy_0002', 'dev_busy_0003', 'mobile');
    assert.equal(retry.first.body.type, 'joined');
    desktop.destroy();
    retry.destroy();
  } finally {
    await relay.close();
  }
});

test('a self-hosted relay with a connection cap still answers with a plain HTTP 503', async () => {
  const { relay, port } = await start({ maxConnections: 1, official: false }, {});
  try {
    const first = await join(port, 'room_plain_0001', 'dev_plain_0001', 'desktop');
    const second = await connectRelayClient(port);
    assert.equal(second.statusCode, 503);
    first.destroy();
  } finally {
    await relay.close();
  }
});

test('one device cannot hold more connections than its cap in a room, cross-room claims stay isolated, and slots return on leave', async () => {
  let unblockAuth;
  const authGate = new Promise((resolve) => {
    unblockAuth = resolve;
  });
  const relay = createRelayServer({
    env: OFFICIAL_ENV,
    config: { port: 0, host: '127.0.0.1', metricsPort: 0, maxConnectionsPerDevice: 2 },
    verifyAuth: async () => {
      await authGate;
      return { allowed: true, tier: 'official', limits: {} };
    },
  });
  const { port } = await relay.listen();
  const clients = [];
  try {
    const a = await connectRelayClient(port);
    const b = await connectRelayClient(port);
    const otherRoom = await connectRelayClient(port);
    const c = await connectRelayClient(port);
    clients.push(a, b, otherRoom, c);

    a.sendJson({ type: 'join', roomId: 'room_dev_cap_0001', deviceId: 'dev_phone_cap_01', role: 'mobile', authToken: 'tok' });
    b.sendJson({ type: 'join', roomId: 'room_dev_cap_0001', deviceId: 'dev_phone_cap_01', role: 'mobile', authToken: 'tok' });
    otherRoom.sendJson({ type: 'join', roomId: 'room_dev_cap_0002', deviceId: 'dev_phone_cap_01', role: 'mobile', authToken: 'tok' });
    await new Promise((resolve) => setTimeout(resolve, 40));

    c.sendJson({ type: 'join', roomId: 'room_dev_cap_0001', deviceId: 'dev_phone_cap_01', role: 'mobile', authToken: 'tok' });
    const rejected = await c.nextMessage();
    assert.equal(rejected.body.code, 'DEVICE_LIMIT');

    unblockAuth();
    assert.equal((await otherRoom.nextMessage()).body.type, 'joined');
    b.destroy();
    a.destroy();
    await new Promise((resolve) => setTimeout(resolve, 100));

    const d = await connectRelayClient(port);
    clients.push(d);
    d.sendJson({ type: 'join', roomId: 'room_dev_cap_0001', deviceId: 'dev_phone_cap_01', role: 'mobile', authToken: 'tok' });
    assert.equal((await d.nextMessage()).body.type, 'joined');
  } finally {
    unblockAuth?.();
    clients.forEach((client) => client.destroy?.());
    await relay.close();
  }
});

test('an official room holds a computer and three phones and turns the fifth device away', async () => {
  const { relay, port } = await start();
  const clients = [];
  const fullRoom = createNodeRoomCredentials();
  try {
    const desk = await join(port, fullRoom.roomId, 'dev_full_desk_1', 'desktop', {}, { roomProof: fullRoom.signProof('dev_full_desk_1') });
    clients.push(desk);
    assert.equal(desk.first.body.type, 'joined');
    for (let index = 1; index <= 3; index += 1) {
      const phone = await join(port, fullRoom.roomId, `dev_full_phone_${index}`);
      clients.push(phone);
      assert.equal(phone.first.body.type, 'joined');
    }
    const fifth = await join(port, fullRoom.roomId, 'dev_full_phone_9');
    clients.push(fifth);
    assert.equal(fifth.first.body.code, 'ROOM_FULL');
  } finally {
    clients.forEach((client) => client.destroy?.());
    await relay.close();
  }
});

test('a room nobody talks in is closed with ROOM_IDLE while a busy room is left alone', async () => {
  const { relay, port } = await start({ roomIdleMs: 400 });
  try {
    const idle = await join(port, 'room_idle_0001', 'dev_idle_0001', 'desktop');
    const busyDesk = await join(port, 'room_busy_idle1', 'dev_idle_0002', 'desktop');
    const busyPhone = await join(port, 'room_busy_idle1', 'dev_idle_0003');
    await busyDesk.nextMessage();
    for (let index = 0; index < 6; index += 1) {
      busyPhone.sendJson({ type: 'cipher', iv: 'aXZpdml2aXZpdg==', data: 'aGVsbG8=', seq: index });
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    const notice = await idle.nextMessage();
    assert.equal(notice.body.code, 'ROOM_IDLE');
    assert.equal((await idle.waitClose()).code, CLOSE_CODE.IDLE);
    await new Promise((resolve) => setTimeout(resolve, 150));
    assert.equal(relay.getStats().rooms, 1);
    busyDesk.destroy();
    busyPhone.destroy();
  } finally {
    await relay.close();
  }
});

test('reconnecting in a loop does not reset the traffic budget of a device', async () => {
  const { relay, port } = await start({ maxFramesPerWindow: 4 });
  try {
    let refused = 0;
    for (let round = 0; round < 5; round += 1) {
      const client = await join(port, 'room_loop_0001', 'dev_loop_0001');
      for (let index = 0; index < 3; index += 1) {
        client.sendJson({ type: 'cipher', iv: 'aXZpdml2aXZpdg==', data: 'aGVsbG8=' });
      }
      await new Promise((resolve) => setTimeout(resolve, 80));
      client.destroy();
      await new Promise((resolve) => setTimeout(resolve, 40));
    }
    refused = relay.metrics.snapshot().rejects.frame_rate ?? 0;
    assert.ok(refused >= 1);
  } finally {
    await relay.close();
  }
});

test('the metrics endpoint answers on its own port and carries no room, device, address or token', async () => {
  const { relay, port } = await start();
  try {
    const metricsAddr = await relay.listenMetrics(0, '127.0.0.1');
    const phone = await join(port, 'room_secret_name_01', 'dev_secret_name_01', 'desktop', { 'X-Forwarded-For': '203.0.113.77' });
    const text = await (await fetch(`http://127.0.0.1:${metricsAddr.port}/metrics`)).text();
    for (const name of ['fuyu_relay_rooms 1', 'fuyu_relay_connections 1', 'fuyu_relay_memory_rss_bytes', 'fuyu_relay_connections_max 5000']) {
      assert.ok(text.includes(name), name);
    }
    const json = await (await fetch(`http://127.0.0.1:${metricsAddr.port}/metrics.json`)).text();
    for (const secret of [provedRoom('room_secret_name_01').roomId, 'room_secret_name_01', 'dev_secret_name_01', '203.0.113.77', '127.0.0.1']) {
      assert.equal(text.includes(secret) || json.includes(secret), false, secret);
    }
    assert.equal((await fetch(`http://127.0.0.1:${metricsAddr.port}/ws`)).status, 404);
    assert.equal(relay.getStats().mode, 'official');
    phone.destroy();
  } finally {
    await relay.close();
  }
});

test('the healthz document of a self-hosted relay has no new fields', async () => {
  const { relay } = await start({}, {});
  try {
    assert.deepEqual(Object.keys(relay.getStats()).sort(), ['authMode', 'connections', 'ok', 'protocolVersion', 'push', 'pushEnabled', 'rooms', 'service', 'uptimeSec', 'version']);
  } finally {
    await relay.close();
  }
});
