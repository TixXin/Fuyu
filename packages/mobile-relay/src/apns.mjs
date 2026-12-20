import { connect } from 'node:http2';
import { createPrivateKey, sign } from 'node:crypto';

export const APNS_ORIGINS = Object.freeze({
  production: 'https://api.push.apple.com',
  sandbox: 'https://api.sandbox.push.apple.com',
});
const TOKEN_REFRESH_MS = 50 * 60_000;
const TOKEN_MIN_AGE_MS = 20 * 60_000;
const GONE_REASONS = new Set(['Unregistered', 'BadDeviceToken', 'DeviceTokenNotForTopic', 'ExpiredToken']);
const B64 = (value) => Buffer.from(value).toString('base64url');

export function loadApnsKey(pem) {
  try {
    const key = createPrivateKey({ key: pem, format: 'pem' });
    if (key.asymmetricKeyType !== 'ec') {
      throw new Error('wrong type');
    }
    return key;
  } catch {
    throw new Error('APNs key is not a PKCS#8 EC private key (.p8)');
  }
}

export function signApnsJwt({ key, keyId, teamId }, nowMs = Date.now()) {
  const header = B64(JSON.stringify({ alg: 'ES256', kid: keyId }));
  const claims = B64(JSON.stringify({ iss: teamId, iat: Math.floor(nowMs / 1000) }));
  const signature = sign('sha256', Buffer.from(`${header}.${claims}`), { key, dsaEncoding: 'ieee-p1363' });
  return `${header}.${claims}.${signature.toString('base64url')}`;
}

export function isLiveActivityMessage(message) {
  return message.kind === 'la-update' || message.kind === 'la-end';
}

export function apnsPayload(message) {
  if (isLiveActivityMessage(message)) {
    const live = message.live ?? {};
    const aps = {
      timestamp: live.timestamp,
      event: live.event ?? (message.kind === 'la-end' ? 'end' : 'update'),
      'content-state': { e: message.envelope },
    };
    if (live.staleDate !== undefined) aps['stale-date'] = live.staleDate;
    if (live.dismissalDate !== undefined) aps['dismissal-date'] = live.dismissalDate;
    if (live.relevanceScore !== undefined) aps['relevance-score'] = live.relevanceScore;
    if (live.alert) aps.alert = { 'title-loc-key': 'fuyu.push.title', 'loc-key': 'fuyu.push.body' };
    return { aps };
  }
  const aps = { alert: { 'title-loc-key': 'fuyu.push.title', 'loc-key': 'fuyu.push.body' }, 'mutable-content': 1 };
  if (message.kind !== 'update') {
    aps.sound = 'default';
  }
  return { aps, fuyu: message.envelope };
}

export function createApnsSender({ key, keyId, teamId, topic, origins = APNS_ORIGINS, timeoutMs = 10_000, now = () => Date.now() }) {
  const sessions = new Map();
  let cached = null;

  function bearer(force = false) {
    const at = now();
    if (!cached || at - cached.at >= TOKEN_REFRESH_MS || (force && at - cached.at >= TOKEN_MIN_AGE_MS)) {
      cached = { at, token: signApnsJwt({ key, keyId, teamId }, at) };
    }
    return cached.token;
  }

  function session(environment) {
    const origin = origins[environment] ?? origins.production;
    const existing = sessions.get(origin);
    if (existing && !existing.closed && !existing.destroyed) {
      return existing;
    }
    const created = connect(origin);
    created.on('error', () => sessions.delete(origin));
    created.on('close', () => sessions.delete(origin));
    created.on('goaway', () => sessions.delete(origin));
    created.unref();
    sessions.set(origin, created);
    return created;
  }

  function request(message, token) {
    return new Promise((resolve) => {
      let client;
      try {
        client = session(message.environment);
      } catch {
        resolve({ status: 0, reason: '' });
        return;
      }
      const live = isLiveActivityMessage(message);
      const headers = {
        ':method': 'POST',
        ':path': `/3/device/${encodeURIComponent(message.token)}`,
        authorization: `bearer ${token}`,
        'apns-topic': live ? `${topic}.push-type.liveactivity` : topic,
        'apns-push-type': live ? 'liveactivity' : 'alert',
        'apns-priority': live ? String(message.live?.priority === 10 ? 10 : 5) : message.kind === 'update' ? '5' : '10',
        'apns-expiration': String(Math.floor(now() / 1000) + message.ttlSeconds),
        'content-type': 'application/json',
      };
      if (!live && message.collapseId) {
        headers['apns-collapse-id'] = message.collapseId;
      }
      let stream;
      try {
        stream = client.request(headers);
      } catch {
        sessions.delete(origins[message.environment] ?? origins.production);
        resolve({ status: 0, reason: '' });
        return;
      }
      let status = 0;
      const chunks = [];
      stream.setTimeout(timeoutMs, () => stream.close());
      stream.on('response', (head) => {
        status = Number(head[':status']) || 0;
      });
      stream.on('data', (chunk) => chunks.push(chunk));
      stream.on('error', () => resolve({ status: 0, reason: '' }));
      stream.on('close', () => {
        let reason = '';
        try {
          reason = JSON.parse(Buffer.concat(chunks).toString('utf8')).reason ?? '';
        } catch {
          reason = '';
        }
        resolve({ status, reason: typeof reason === 'string' ? reason : '' });
      });
      stream.end(JSON.stringify(apnsPayload(message)));
    });
  }

  async function send(message) {
    let result = await request(message, bearer());
    if (result.status === 403 && result.reason === 'ExpiredProviderToken') {
      result = await request(message, bearer(true));
    }
    return classifyApns(result);
  }

  function close() {
    for (const client of sessions.values()) {
      client.close();
    }
    sessions.clear();
  }

  return Object.freeze({ send, close });
}

export function classifyApns({ status, reason }) {
  if (status === 200) {
    return { ok: true };
  }
  if (status === 410 || (status === 400 && GONE_REASONS.has(reason))) {
    return { ok: false, gone: true };
  }
  const retryable = status === 0 || status === 429 || status >= 500;
  return { ok: false, retryable, status };
}
