#!/usr/bin/env node
import { readFileSync, writeFileSync } from 'node:fs';

const args = Object.fromEntries(process.argv.slice(2).map((arg) => arg.replace(/^--/, '').split('=')).map(([key, value]) => [key, value ?? 'true']));
const base = args.url ?? process.env.FUYU_CHECK_METRICS_URL ?? '';
const stateFile = args.state ?? process.env.FUYU_CHECK_STATE_FILE ?? '';
const full = Number(args['full-ratio'] ?? 0.8);
const memoryMb = Number(args['memory-mb'] ?? 400);
const failRatio = Number(args['push-fail-ratio'] ?? 0.5);

if (!base) {
  process.stderr.write('usage: check.mjs --url=http://<metrics host>:<port> [--state=<file>] [--full-ratio=0.8] [--memory-mb=400] [--push-fail-ratio=0.5]\n');
  process.exit(3);
}

let now;
try {
  const res = await fetch(`${base.replace(/\/+$/, '')}/metrics.json`, { signal: AbortSignal.timeout(5000) });
  if (!res.ok) {
    throw new Error(`status ${res.status}`);
  }
  now = await res.json();
} catch (error) {
  process.stdout.write(`CRITICAL metrics unreachable: ${error.message}\n`);
  process.exit(2);
}

let before = null;
if (stateFile) {
  try {
    before = JSON.parse(readFileSync(stateFile, 'utf8'));
  } catch {
    before = null;
  }
  try {
    writeFileSync(stateFile, JSON.stringify({ uptimeSec: now.uptimeSec, rejects: now.rejects, push: now.push, counters: now.counters }), { mode: 0o600 });
  } catch {
    process.stdout.write('WARNING cannot write the state file, only absolute numbers are checked\n');
  }
}
if (before && now.uptimeSec < before.uptimeSec) {
  before = null;
}

const delta = (group, key) => (now[group]?.[key] ?? 0) - (before?.[group]?.[key] ?? 0);
const critical = [];
const warning = [];

if (now.maxConnections > 0 && now.connections >= now.maxConnections) {
  critical.push(`connections at the cap (${now.connections}/${now.maxConnections})`);
} else if (now.maxConnections > 0 && now.connections / now.maxConnections >= full) {
  warning.push(`connections at ${Math.round((now.connections / now.maxConnections) * 100)}% of the cap`);
}
if (now.maxRooms > 0 && now.rooms / now.maxRooms >= full) {
  warning.push(`rooms at ${Math.round((now.rooms / now.maxRooms) * 100)}% of the cap`);
}
if (before && delta('rejects', 'busy') > 0) {
  critical.push(`${delta('rejects', 'busy')} phones were turned away because the relay was full since the last check`);
}
if (before && delta('rejects', 'room_capacity') > 0) {
  critical.push(`${delta('rejects', 'room_capacity')} new rooms refused since the last check`);
}
if (now.rssBytes / 1048576 >= memoryMb) {
  warning.push(`memory ${Math.round(now.rssBytes / 1048576)} MB is over ${memoryMb} MB`);
}
const sent = before ? Object.entries(now.push ?? {}).reduce((sum, [key]) => sum + (key.endsWith('|sent') ? delta('push', key) : 0), 0) : 0;
const failed = before ? Object.entries(now.push ?? {}).reduce((sum, [key]) => sum + (key.endsWith('|failed') ? delta('push', key) : 0), 0) : 0;
if (sent + failed >= 10 && failed / (sent + failed) >= failRatio) {
  critical.push(`${failed} of ${sent + failed} pushes failed since the last check`);
}
if (before && delta('counters', 'revoked_store_error') > 0) {
  warning.push('the revoked list could not be written to disk');
}

const summary = `rooms=${now.rooms} connections=${now.connections}/${now.maxConnections || 'unlimited'} rss=${Math.round(now.rssBytes / 1048576)}MB`;
if (critical.length > 0) {
  process.stdout.write(`CRITICAL ${[...critical, ...warning].join('; ')} (${summary})\n`);
  process.exit(2);
}
if (warning.length > 0) {
  process.stdout.write(`WARNING ${warning.join('; ')} (${summary})\n`);
  process.exit(1);
}
process.stdout.write(`OK ${summary}\n`);
