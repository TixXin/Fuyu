import { createCipheriv, createDecipheriv, createHmac, hkdfSync, randomBytes, timingSafeEqual } from 'node:crypto';

export const GRANT_PREFIX = 'g1.';
export const CLOCK_SKEW_MS = 300_000;
const GRANT_AAD = Buffer.from('fuyu-push-grant/1', 'utf8');
const B64URL = /^[A-Za-z0-9_-]+$/;
const ROOM_TAG = /^[A-Za-z0-9_-]{16,64}$/;
const TOKEN = /^[A-Za-z0-9._:+/=-]{8,512}$/;
const PLATFORMS = new Set(['apns', 'fcm']);
const ENVIRONMENTS = new Set(['production', 'sandbox']);
const PURPOSES = new Set(['push', 'la']);

export function isB64Url(value, min, max) {
  return typeof value === 'string' && value.length >= min && value.length <= max && B64URL.test(value);
}

export function deriveGrantKey(secret) {
  if (typeof secret !== 'string' || secret.length < 32) {
    throw new Error('FUYU_PUSH_GRANT_SECRET must be at least 32 characters');
  }
  return Buffer.from(hkdfSync('sha256', Buffer.from(secret, 'utf8'), Buffer.from('fuyu-push-grant', 'utf8'), Buffer.from('fuyu-push/v1 grant-seal', 'utf8'), 32));
}

export function validateGrantRequest(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return { ok: false, code: 'INVALID_BODY' };
  }
  const allowed = new Set(['platform', 'token', 'environment', 'language', 'wakeKey', 'room', 'purpose']);
  if (Object.keys(body).some((key) => !allowed.has(key))) {
    return { ok: false, code: 'UNEXPECTED_FIELD' };
  }
  if (!PLATFORMS.has(body.platform)) {
    return { ok: false, code: 'INVALID_PLATFORM' };
  }
  const purpose = body.purpose ?? 'push';
  if (!PURPOSES.has(purpose)) {
    return { ok: false, code: 'INVALID_PURPOSE' };
  }
  if (purpose === 'la' && body.platform !== 'apns') {
    return { ok: false, code: 'INVALID_PLATFORM' };
  }
  if (typeof body.token !== 'string' || !TOKEN.test(body.token)) {
    return { ok: false, code: 'INVALID_TOKEN' };
  }
  const environment = body.environment ?? 'production';
  if (!ENVIRONMENTS.has(environment)) {
    return { ok: false, code: 'INVALID_ENVIRONMENT' };
  }
  const language = body.language === 'zh' ? 'zh' : 'en';
  if (!isB64Url(body.wakeKey, 43, 43)) {
    return { ok: false, code: 'INVALID_WAKE_KEY' };
  }
  if (typeof body.room !== 'string' || !ROOM_TAG.test(body.room)) {
    return { ok: false, code: 'INVALID_ROOM' };
  }
  return { ok: true, value: { platform: body.platform, token: body.token, environment, language, wakeKey: body.wakeKey, room: body.room, purpose } };
}

export function sealGrant(key, request, ttlMs, now = Date.now()) {
  const claims = {
    v: 1,
    id: randomBytes(12).toString('base64url'),
    p: request.platform,
    t: request.token,
    e: request.environment,
    l: request.language,
    w: request.wakeKey,
    r: request.room,
    ...(request.purpose === 'la' ? { u: 'la' } : {}),
    iat: now,
    exp: now + ttlMs,
  };
  const iv = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', key, iv);
  cipher.setAAD(GRANT_AAD);
  const body = Buffer.concat([cipher.update(JSON.stringify(claims), 'utf8'), cipher.final(), cipher.getAuthTag()]);
  return { grant: `${GRANT_PREFIX}${Buffer.concat([iv, body]).toString('base64url')}`, claims };
}

export function openGrantWithAny(keys, grant) {
  for (let index = 0; index < keys.length; index += 1) {
    const claims = openGrant(keys[index], grant);
    if (claims) {
      return { claims, previous: index > 0 };
    }
  }
  return null;
}

export function openGrant(key, grant) {
  if (typeof grant !== 'string' || !grant.startsWith(GRANT_PREFIX) || grant.length > 2048) {
    return null;
  }
  const raw = Buffer.from(grant.slice(GRANT_PREFIX.length), 'base64url');
  if (raw.length < 12 + 16 + 2) {
    return null;
  }
  try {
    const decipher = createDecipheriv('aes-256-gcm', key, raw.subarray(0, 12));
    decipher.setAAD(GRANT_AAD);
    decipher.setAuthTag(raw.subarray(raw.length - 16));
    const plain = Buffer.concat([decipher.update(raw.subarray(12, raw.length - 16)), decipher.final()]);
    const claims = JSON.parse(plain.toString('utf8'));
    return claims && claims.v === 1 && typeof claims.id === 'string' ? claims : null;
  } catch {
    return null;
  }
}

export function wakeMessage(fields) {
  const { v, d, n, c } = fields.envelope;
  const base = ['fuyu-push-wake/1', fields.grant, String(fields.ts), fields.nonce, fields.kind, String(v), d, n, c, fields.collapseId ?? '', String(fields.ttlSeconds)];
  if (!fields.live) {
    return base.join('\n');
  }
  const live = fields.live;
  return [
    ...base,
    live.event,
    String(live.timestamp),
    live.priority === undefined ? '' : String(live.priority),
    live.staleDate === undefined ? '' : String(live.staleDate),
    live.dismissalDate === undefined ? '' : String(live.dismissalDate),
    live.relevanceScore === undefined ? '' : String(live.relevanceScore),
    live.alert ? '1' : '',
  ].join('\n');
}

export function revokeMessage(fields) {
  return ['fuyu-push-revoke/1', fields.grant, String(fields.ts), fields.nonce].join('\n');
}

export function macMatches(wakeKey, message, mac) {
  if (!isB64Url(mac, 43, 43)) {
    return false;
  }
  const expected = createHmac('sha256', Buffer.from(wakeKey, 'base64url')).update(message, 'utf8').digest();
  const given = Buffer.from(mac, 'base64url');
  return given.length === expected.length && timingSafeEqual(given, expected);
}

export class ReplayGuard {
  constructor(maxEntries = 200_000) {
    this.maxEntries = maxEntries;
    this.seen = new Map();
  }

  check(grantId, nonce, ts, now = Date.now()) {
    if (!Number.isSafeInteger(ts) || Math.abs(now - ts) > CLOCK_SKEW_MS) {
      return 'STALE';
    }
    const key = `${grantId}:${nonce}`;
    if (this.seen.has(key)) {
      return 'REPLAY';
    }
    if (this.seen.size >= this.maxEntries) {
      this.sweep(now);
      if (this.seen.size >= this.maxEntries) {
        return 'BUSY';
      }
    }
    this.seen.set(key, ts + CLOCK_SKEW_MS);
    return null;
  }

  sweep(now = Date.now()) {
    for (const [key, expiresAt] of this.seen) {
      if (expiresAt <= now) {
        this.seen.delete(key);
      }
    }
  }

  clear() {
    this.seen.clear();
  }
}

export class RevokedGrants {
  constructor(maxEntries = 100_000) {
    this.maxEntries = maxEntries;
    this.revoked = new Map();
  }

  add(claims, now = Date.now()) {
    if (this.revoked.size >= this.maxEntries) {
      this.sweep(now);
    }
    if (this.revoked.size < this.maxEntries) {
      this.revoked.set(claims.id, claims.exp);
    }
  }

  has(id) {
    return this.revoked.has(id);
  }

  sweep(now = Date.now()) {
    for (const [id, exp] of this.revoked) {
      if (exp <= now) {
        this.revoked.delete(id);
      }
    }
  }

  clear() {
    this.revoked.clear();
  }
}
