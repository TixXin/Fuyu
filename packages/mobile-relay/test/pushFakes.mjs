import { createHmac, generateKeyPairSync, randomBytes, verify } from 'node:crypto';
import { createServer as createHttpServer } from 'node:http';
import { createServer as createHttp2Server } from 'node:http2';
import { createRelayServer } from '../src/relay.mjs';
import { revokeMessage, wakeMessage } from '../src/pushGrant.mjs';

export function testKeys() {
  const apns = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
  const google = generateKeyPairSync('rsa', { modulusLength: 2048 });
  return {
    apnsPem: apns.privateKey.export({ type: 'pkcs8', format: 'pem' }),
    apnsPublic: apns.publicKey,
    googlePem: google.privateKey.export({ type: 'pkcs8', format: 'pem' }),
    googlePublic: google.publicKey,
    grantSecret: randomBytes(32).toString('base64url'),
  };
}

export function verifyJwt(jwt, publicKey, ecdsa) {
  const [header, claims, signature] = jwt.split('.');
  const ok = verify('sha256', Buffer.from(`${header}.${claims}`), ecdsa ? { key: publicKey, dsaEncoding: 'ieee-p1363' } : publicKey, Buffer.from(signature, 'base64url'));
  return ok ? { header: JSON.parse(Buffer.from(header, 'base64url')), claims: JSON.parse(Buffer.from(claims, 'base64url')) } : null;
}

export async function startFakeApns(answer = () => ({ status: 200 })) {
  const received = [];
  const server = createHttp2Server();
  server.on('stream', (stream, headers) => {
    const chunks = [];
    stream.on('data', (chunk) => chunks.push(chunk));
    stream.on('end', () => {
      const raw = Buffer.concat(chunks);
      received.push({ headers, raw, body: JSON.parse(raw.toString('utf8')) });
      const reply = answer(headers, received.length);
      stream.respond({ ':status': reply.status, 'content-type': 'application/json' });
      stream.end(reply.reason ? JSON.stringify({ reason: reply.reason }) : '');
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { received, origin: `http://127.0.0.1:${server.address().port}`, close: () => new Promise((resolve) => server.close(resolve)) };
}

export async function startFakeFcm(answer = () => ({ status: 200, body: { name: 'projects/p/messages/1' } })) {
  const tokens = [];
  const sends = [];
  let issued = 0;
  const server = createHttpServer((req, res) => {
    const chunks = [];
    req.on('data', (chunk) => chunks.push(chunk));
    req.on('end', () => {
      const raw = Buffer.concat(chunks);
      if (req.url === '/token') {
        issued += 1;
        tokens.push(Object.fromEntries(new URLSearchParams(raw.toString('utf8'))));
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ access_token: `fcm-access-${issued}`, expires_in: 3600 }));
        return;
      }
      sends.push({ url: req.url, auth: req.headers.authorization, raw, body: JSON.parse(raw.toString('utf8')) });
      const reply = answer(sends.length);
      res.writeHead(reply.status, { 'content-type': 'application/json' });
      res.end(JSON.stringify(reply.body ?? {}));
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;
  return { tokens, sends, origin, close: () => new Promise((resolve) => server.close(resolve)) };
}

export function pushEnv(keys, extra = {}) {
  return {
    FUYU_PUSH_ENABLED: 'true',
    FUYU_PUSH_GRANT_SECRET: keys.grantSecret,
    FUYU_APNS_KEY: keys.apnsPem,
    FUYU_APNS_KEY_ID: 'KEYID12345',
    FUYU_APNS_TEAM_ID: 'TEAMID1234',
    FUYU_APNS_TOPIC: 'com.tixxin.fuyu.mobile',
    FUYU_FCM_SERVICE_ACCOUNT: JSON.stringify({ client_email: 'push@test.iam.example', private_key: keys.googlePem, project_id: 'fuyu-test' }),
    ...extra,
  };
}

export async function startPushRelay({ env, apns, fcm, config = {}, now }) {
  const relay = createRelayServer({
    env,
    config: { port: 0, host: '127.0.0.1', ...config },
    pushOrigins: { apns: apns ? { production: apns.production ?? apns.origin, sandbox: apns.sandbox ?? apns.origin } : undefined, fcm: fcm?.origin, fcmToken: fcm ? `${fcm.origin}/token` : undefined },
    now,
  });
  const { port } = await relay.listen();
  const base = `http://127.0.0.1:${port}`;
  const post = async (path, body, headers = {}) => {
    const res = await fetch(`${base}${path}`, { method: 'POST', headers: { 'content-type': 'application/json', ...headers }, body: typeof body === 'string' ? body : JSON.stringify(body) });
    return { status: res.status, body: await res.json() };
  };
  return { relay, base, post };
}

export function wakeKey() {
  return randomBytes(32).toString('base64url');
}

export function roomTag() {
  return randomBytes(16).toString('base64url');
}

export function fakeEnvelope() {
  return { v: 1, d: 'desk-test-0001', n: randomBytes(12).toString('base64url'), c: randomBytes(96).toString('base64url') };
}

export function signedWake(key, grant, fields = {}) {
  const wake = { grant, ts: Date.now(), nonce: randomBytes(16).toString('base64url'), kind: 'alert', envelope: fakeEnvelope(), ttlSeconds: 600, ...fields };
  if (wake.collapseId === undefined) {
    delete wake.collapseId;
  }
  return { ...wake, mac: createHmac('sha256', Buffer.from(key, 'base64url')).update(wakeMessage(wake)).digest('base64url') };
}

export function signedRevoke(key, grant, ts = Date.now()) {
  const body = { grant, ts, nonce: randomBytes(16).toString('base64url') };
  return { ...body, mac: createHmac('sha256', Buffer.from(key, 'base64url')).update(revokeMessage(body)).digest('base64url') };
}
