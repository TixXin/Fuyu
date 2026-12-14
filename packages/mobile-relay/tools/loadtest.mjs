#!/usr/bin/env node
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createNodeRoomCredentials } from '../src/roomProof.mjs';

const args = Object.fromEntries(process.argv.slice(2).map((arg) => arg.replace(/^--/, '').split('=')).map(([key, value]) => [key, value ?? 'true']));
const pairs = Number(args.pairs ?? 200);
const seconds = Number(args.seconds ?? 20);
const rate = Number(args.rate ?? 1);
const bytes = Number(args.bytes ?? 600);
const official = args.official !== 'false';
const here = dirname(fileURLToPath(import.meta.url));
const metricsPort = 20000 + Math.floor(Math.random() * 20000);

const env = {
  ...process.env,
  FUYU_RELAY_HOST: '127.0.0.1',
  FUYU_RELAY_PORT: '0',
  FUYU_RELAY_METRICS_PORT: String(metricsPort),
  FUYU_RELAY_MAX_CONNECTIONS_PER_IP: '100000',
  FUYU_RELAY_MAX_UPGRADES_PER_WINDOW: '1000000',
  FUYU_RELAY_MAX_CONNECTIONS: String(Math.max(pairs * 2 + 10, 5000)),
  FUYU_RELAY_MAX_ROOMS: String(Math.max(pairs + 10, 3000)),
  ...(official ? { FUYU_RELAY_MODE: 'official' } : {}),
};
const server = spawn(process.execPath, [join(here, '..', 'src', 'cli.mjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
server.stderr.on('data', (chunk) => process.stderr.write('SERVER: ' + chunk));
let stopped = false;
const stop = () => {
  if (!stopped) {
    stopped = true;
    server.kill('SIGTERM');
  }
};
process.on('exit', stop);
process.on('SIGINT', () => {
  stop();
  process.exit(130);
});

const started = await new Promise((resolve, reject) => {
  server.stdout.once('data', (chunk) => resolve(JSON.parse(chunk.toString().split('\n')[0])));
  server.once('exit', () => reject(new Error('relay exited early')));
});
const url = `ws://127.0.0.1:${started.port}/ws`;

const b64 = (size) => randomBytes(size).toString('base64');
process.on('uncaughtException', (error) => {
  if (error?.code !== 'ECONNRESET') {
    throw error;
  }
});
const stats = { opened: 0, failed: 0, dropped: 0, sent: 0, received: 0, rtts: [], errors: {} };
const sockets = [];

function client(roomId, deviceId, role, onCipher, roomProof = undefined) {
  return new Promise((resolve) => {
    const ws = new WebSocket(url);
    const done = (ok) => resolve(ok ? ws : null);
    ws.onopen = () => ws.send(JSON.stringify({ type: 'join', roomId, deviceId, role, ...(roomProof ? { roomProof } : {}) }));
    ws.onmessage = (event) => {
      const msg = JSON.parse(event.data);
      if (msg.type === 'joined') {
        stats.opened += 1;
        done(true);
      } else if (msg.type === 'cipher') {
        onCipher(msg);
      } else if (msg.type === 'error') {
        stats.errors[msg.code] = (stats.errors[msg.code] ?? 0) + 1;
      }
    };
    ws.onclose = () => {
      if (!stopped && stats.running) {
        stats.dropped += 1;
      }
      done(false);
    };
    ws.onerror = () => {};
  });
}

async function sample() {
  const res = await fetch(`http://127.0.0.1:${metricsPort}/metrics.json`);
  return res.json();
}

const idle = await sample();
const payload = b64(bytes);
const pending = [];
for (let index = 0; index < pairs; index += 1) {
  const creds = official ? createNodeRoomCredentials() : null;
  const room = creds ? creds.roomId : `load_room_${index}_${randomBytes(6).toString('hex')}`;
  pending.push(
    (async () => {
      const deskId = `load_desk_${index}_${randomBytes(4).toString('hex')}`;
      const desktop = await client(room, deskId, 'desktop', (msg) => {
        desktop.send(JSON.stringify({ type: 'cipher', to: msg.from, iv: msg.iv, data: msg.data, seq: msg.seq }));
      }, creds ? creds.signProof(deskId) : undefined);
      const phone = await client(room, `load_phone_${index}_${randomBytes(4).toString('hex')}`, 'mobile', (msg) => {
        stats.received += 1;
        stats.rtts.push(Date.now() - Number(msg.seq));
      });
      if (!desktop || !phone) {
        stats.failed += 1;
        return;
      }
      sockets.push(desktop, phone);
      const timer = setInterval(() => {
        phone.send(JSON.stringify({ type: 'cipher', iv: b64(12), data: payload, seq: Date.now() }));
        stats.sent += 1;
      }, 1000 / rate + Math.random() * 50);
      sockets.timers = [...(sockets.timers ?? []), timer];
    })(),
  );
  if (index % 50 === 49) {
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}
await Promise.all(pending);
stats.running = true;
const runStart = Date.now();
const idleCpu = (await sample()).cpuSeconds;
const peak = [];
const end = Date.now() + seconds * 1000;
while (Date.now() < end) {
  await new Promise((resolve) => setTimeout(resolve, 1000));
  peak.push((await sample()).rssBytes);
}
const final = await sample();
stats.running = false;
(sockets.timers ?? []).forEach(clearInterval);
sockets.forEach((ws) => ws.close());
stop();

const sorted = stats.rtts.sort((a, b) => a - b);
const at = (p) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? null;
const mb = (n) => Math.round(n / 1048576);
const connections = pairs * 2 - stats.failed * 2;
process.stdout.write(
  `${JSON.stringify({
    mode: official ? 'official' : 'self-hosted',
    pairs,
    seconds,
    framesPerSecondPerPair: rate,
    payloadBytes: bytes,
    connected: connections,
    failedPairs: stats.failed,
    dropped: stats.dropped,
    sent: stats.sent,
    echoed: stats.received,
    rttMs: { p50: at(0.5), p95: at(0.95), p99: at(0.99), max: sorted.at(-1) ?? null },
    serverRssMb: { idleStart: mb(idle.rssBytes), end: mb(final.rssBytes), peak: mb(Math.max(...peak)) },
    serverCpuPercentOfOneCore: Math.round(((final.cpuSeconds - idleCpu) / ((Date.now() - runStart) / 1000)) * 100),
    serverKbPerConnection: connections > 0 ? Math.round((final.rssBytes - idle.rssBytes) / 1024 / connections) : null,
    rejected: final.rejects,
    errors: stats.errors,
  }, null, 2)}\n`,
);
process.exit(0);
