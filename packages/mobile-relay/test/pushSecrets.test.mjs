import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { loadPushSecrets } from '../src/pushSecrets.mjs';
import { pushEnv, roomTag, testKeys, wakeKey } from './pushFakes.mjs';

const CLI = fileURLToPath(new URL('../src/cli.mjs', import.meta.url));
const keys = testKeys();
const scratch = mkdtempSync(join(tmpdir(), 'fuyu-push-secrets-'));
after(() => rmSync(scratch, { recursive: true, force: true }));

function secretsIn(text, extra = []) {
  const pemLines = [keys.apnsPem, keys.googlePem].flatMap((pem) => pem.split('\n').filter((line) => line.length > 20 && !line.startsWith('-----')));
  return [...pemLines, keys.grantSecret, 'PRIVATE KEY', ...extra].filter((secret) => text.includes(secret));
}

function runCli(env, until) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [CLI], { env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, FUYU_RELAY_HOST: '127.0.0.1', FUYU_RELAY_PORT: '0', ...env } });
    let out = '';
    const collect = (chunk) => {
      out += chunk.toString('utf8');
      const started = out.split('\n').map((line) => { try { return JSON.parse(line); } catch { return null; } }).find((line) => line?.event === 'relay-started');
      if (started && until) {
        const next = until;
        until = null;
        void next(started).then(() => child.kill('SIGTERM'));
      }
    };
    child.stdout.on('data', collect);
    child.stderr.on('data', collect);
    child.on('close', (code) => resolve({ code, out }));
  });
}

test('the relay never prints push keys, the grant secret or where the key file lives', async () => {
  const keyPath = join(scratch, 'AuthKey_TEST.p8');
  writeFileSync(keyPath, keys.apnsPem);
  const env = pushEnv(keys, { FUYU_APNS_KEY: '', FUYU_APNS_KEY_PATH: keyPath });
  let health = '';
  let answers = '';
  const run = await runCli(env, async (started) => {
    const base = `http://127.0.0.1:${started.port}`;
    health = await (await fetch(`${base}/healthz`)).text();
    const grant = await fetch(`${base}/v1/push/grant`, { method: 'POST', body: JSON.stringify({ platform: 'apns', token: 'n'.repeat(64), wakeKey: wakeKey(), room: roomTag() }) });
    answers += await grant.text();
    const wake = await fetch(`${base}/v1/wake`, { method: 'POST', body: JSON.stringify({ grant: 'g1.AAAA', ts: Date.now(), nonce: 'n'.repeat(16), kind: 'alert', envelope: { v: 1, d: 'desk-0001', n: 'i'.repeat(16), c: 'c'.repeat(32) }, ttlSeconds: 60, mac: 'm'.repeat(43) }) });
    answers += await wake.text();
  });
  assert.match(run.out, /"push":\{"enabled":true,"apns":true,"fcm":true,"webhook":false\}/);
  assert.match(health, /"pushEnabled":true/);
  assert.match(answers, /"grant":"g1\./);
  assert.deepEqual(secretsIn(run.out + health + answers, [keyPath, scratch]), []);
});

test('broken push settings stop the relay with a message that names the variable, not its value', async () => {
  const missing = join(scratch, 'nowhere', 'AuthKey_MISSING.p8');
  const cases = [
    [{ FUYU_APNS_KEY: '', FUYU_APNS_KEY_PATH: missing }, /FUYU_APNS_KEY_PATH could not be read/],
    [{ FUYU_APNS_KEY: keys.googlePem.replace('PRIVATE KEY', 'PUBLIC KEY') }, /APNs key is not a PKCS#8 EC private key/],
    [{ FUYU_APNS_TEAM_ID: '' }, /APNs needs/],
    [{ FUYU_FCM_SERVICE_ACCOUNT: JSON.stringify({ client_email: 'x@y', private_key: 'not a key' }) }, /private_key is not a PEM/],
  ];
  for (const [patch, expected] of cases) {
    const run = await runCli(pushEnv(keys, patch));
    assert.equal(run.code, 1);
    assert.match(run.out, expected);
    assert.deepEqual(secretsIn(run.out, [missing, 'not a key']), []);
  }
});

test('push secrets come only from the environment and have no built-in fallback', () => {
  assert.throws(() => loadPushSecrets({ FUYU_PUSH_ENABLED: 'true' }), /FUYU_PUSH_GRANT_SECRET is not set/);
  const bare = loadPushSecrets({ FUYU_PUSH_GRANT_SECRET: keys.grantSecret });
  assert.deepEqual([bare.apns, bare.fcm], [null, null]);
  const escaped = loadPushSecrets({ ...pushEnv(keys), FUYU_APNS_KEY: keys.apnsPem.replace(/\n/g, '\\n') });
  assert.equal(escaped.apns.key.asymmetricKeyType, 'ec');
  assert.equal(escaped.fcm.projectId, 'fuyu-test');
});
