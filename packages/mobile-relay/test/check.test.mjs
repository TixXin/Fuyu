import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../tools/check.mjs', import.meta.url));

function serve(read) {
  return new Promise((resolve) => {
    const server = createServer((req, res) => {
      res.setHeader('content-type', 'application/json');
      res.end(JSON.stringify(read()));
    });
    server.listen(0, '127.0.0.1', () => resolve({ url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() }));
  });
}

async function run(url, extra = []) {
  const { spawn } = await import('node:child_process');
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [script, `--url=${url}`, ...extra]);
    let out = '';
    child.stdout.on('data', (chunk) => {
      out += chunk;
    });
    child.on('close', (code) => resolve({ code, out }));
  });
}

const healthy = { rooms: 10, connections: 20, maxConnections: 100, maxRooms: 50, rssBytes: 100 * 1048576, uptimeSec: 100, rejects: {}, push: {}, counters: {} };

test('the check exits 0 when healthy, 1 on warnings, 2 on trouble and 2 when nothing answers', async () => {
  let doc = healthy;
  const server = await serve(() => doc);
  try {
    assert.equal((await run(server.url)).code, 0);
    doc = { ...healthy, connections: 85 };
    assert.equal((await run(server.url)).code, 1);
    doc = { ...healthy, connections: 100 };
    const full = await run(server.url);
    assert.equal(full.code, 2);
    assert.match(full.out, /^CRITICAL/);
  } finally {
    server.close();
  }
  assert.equal((await run('http://127.0.0.1:1')).code, 2);
  assert.equal(spawnSync(process.execPath, [script]).status, 3);
});

test('with a state file it reports phones turned away and failed pushes since the last run', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'fuyu-check-'));
  let doc = healthy;
  const server = await serve(() => doc);
  const state = `--state=${join(dir, 'state.json')}`;
  try {
    assert.equal((await run(server.url, [state])).code, 0);
    doc = { ...healthy, uptimeSec: 160, rejects: { busy: 3 } };
    const busy = await run(server.url, [state]);
    assert.equal(busy.code, 2);
    assert.match(busy.out, /3 phones were turned away/);
    assert.equal((await run(server.url, [state])).code, 0);
    doc = { ...doc, uptimeSec: 220, push: { 'apns|sent': 2, 'apns|failed': 12 } };
    assert.match((await run(server.url, [state])).out, /12 of 14 pushes failed/);
  } finally {
    server.close();
    rmSync(dir, { recursive: true, force: true });
  }
});
