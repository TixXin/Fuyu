import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import net from 'node:net';
import { dirname, join as pathJoin } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { createRelayServer } from '../src/relay.mjs';
import { OPCODE, encodeFrame } from '../src/ws.mjs';
import { connectRelayClient } from './wsClient.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const relayRoot = pathJoin(here, '..');

function sendAndReset(port, requestText, afterFirstChunk = null) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1', () => {
      socket.setNoDelay(true);
      socket.write(requestText);
      if (!afterFirstChunk) {
        socket.resetAndDestroy();
        resolve();
      }
    });
    if (afterFirstChunk) {
      socket.once('data', () => {
        const extra = afterFirstChunk();
        if (extra) socket.write(extra);
        socket.resetAndDestroy();
        resolve();
      });
    }
    socket.on('error', () => resolve());
  });
}

test('S-01: relay process survives peer TCP RST across rejectUpgrade, upgradeWebSocket, CLOSE/_fail finalize, and HTTP, and processes pipelined upgrade head', async (t) => {
  const child = spawn(process.execPath, [pathJoin(relayRoot, 'src', 'cli.mjs')], {
    env: {
      ...process.env,
      FUYU_RELAY_HOST: '127.0.0.1',
      FUYU_RELAY_PORT: '0',
      FUYU_RELAY_METRICS_PORT: '0',
      FUYU_RELAY_MAX_CONNECTIONS_PER_IP: '10000',
      FUYU_RELAY_MAX_UPGRADES_PER_WINDOW: '10000',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stderr = '';
  child.stderr.on('data', (chunk) => {
    stderr += chunk.toString('utf8');
  });
  t.after(() => {
    if (child.exitCode === null) child.kill('SIGTERM');
  });

  const started = await new Promise((resolve, reject) => {
    child.stdout.once('data', (chunk) => resolve(JSON.parse(chunk.toString('utf8').split('\n')[0])));
    child.once('exit', (code) => reject(new Error(`relay exited early (${code}): ${stderr}`)));
  });
  const { port } = started;
  const key = Buffer.alloc(16, 7).toString('base64');
  const validUpgrade = `GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${key}\r\n\r\n`;
  const wrongPathUpgrade = `GET /wrong HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${key}\r\n\r\n`;
  const badKeyUpgrade = `GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: invalid\r\n\r\n`;

  for (let i = 0; i < 15; i += 1) {
    await sendAndReset(port, wrongPathUpgrade);
    await sendAndReset(port, badKeyUpgrade);
    await sendAndReset(port, validUpgrade);
    await sendAndReset(port, validUpgrade, () => encodeFrame(OPCODE.CLOSE, Buffer.from([0x03, 0xe8]), { masked: true }));
    await sendAndReset(port, validUpgrade, () => encodeFrame(OPCODE.TEXT, Buffer.from('unmasked'), { masked: false }));
    await sendAndReset(port, 'GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n');
  }

  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(child.exitCode, null, `relay crashed on peer RST: ${stderr}`);

  const pipelinedReply = await new Promise((resolve, reject) => {
    const socket = net.connect(port, '127.0.0.1', () => {
      const joinPayload = Buffer.from(JSON.stringify({ type: 'join', roomId: 'room_head_test_01', deviceId: 'dev_head_test_01', role: 'mobile' }), 'utf8');
      const frame = encodeFrame(OPCODE.TEXT, joinPayload, { masked: true });
      socket.write(Buffer.concat([Buffer.from(validUpgrade, 'utf8'), frame]));
    });
    const chunks = [];
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error('timed out waiting for joined response from pipelined head frame'));
    }, 1500);
    socket.on('data', (chunk) => {
      chunks.push(chunk);
      const merged = Buffer.concat(chunks).toString('utf8');
      if (merged.includes('"type":"joined"')) {
        clearTimeout(timer);
        socket.destroy();
        resolve(merged);
      }
    });
    socket.on('error', (err) => {
      clearTimeout(timer);
      reject(err);
    });
  });
  assert.match(pipelinedReply, /"type":"joined"/);

  const health = await fetch(`http://127.0.0.1:${port}/healthz`);
  assert.equal(health.status, 200);
  const body = await health.json();
  assert.equal(body.ok, true);
  assert.equal(child.exitCode, null);
});

test('S-05: claiming a victim deviceId in unrelated rooms cannot exhaust its device connection limit in its own room', async () => {
  const relay = createRelayServer({
    env: {},
    config: {
      port: 0,
      host: '127.0.0.1',
      maxConnectionsPerDevice: 2,
      maxConnectionsPerIp: 32,
    },
  });
  const { port } = await relay.listen();
  const attackers = [];
  try {
    for (let i = 0; i < 6; i += 1) {
      const c = await connectRelayClient(port);
      c.sendJson({ type: 'join', roomId: `fake_room_000${i}`, deviceId: 'desk_victim_target', role: 'mobile' });
      const msg = await c.nextMessage();
      assert.equal(msg.body.type, 'joined');
      attackers.push(c);
    }

    const victim = await connectRelayClient(port);
    attackers.push(victim);
    victim.sendJson({ type: 'join', roomId: 'real_victim_room_01', deviceId: 'desk_victim_target', role: 'desktop' });
    const victimReply = await victim.nextMessage();
    assert.equal(victimReply.body.type, 'joined');
  } finally {
    attackers.forEach((c) => c.destroy?.());
    await relay.close();
  }
});

test('S-10: self-hosted Caddyfile proxies push grant and revoke endpoints with 16KB body limit and README documents them', () => {
  const caddy = readFileSync(pathJoin(relayRoot, 'Caddyfile'), 'utf8');
  for (const route of ['/ws', '/healthz', '/v1/wake', '/v1/push/grant', '/v1/push/revoke']) {
    assert.equal(caddy.includes(route), true, `Caddyfile missing ${route}`);
  }
  assert.match(caddy, /max_size\s+16KB/);

  const readme = readFileSync(pathJoin(relayRoot, 'README.md'), 'utf8');
  assert.equal(readme.includes('/v1/push/grant'), true);
  assert.equal(readme.includes('/v1/push/revoke'), true);
});
