import { createHash } from 'node:crypto';
import { APNS_ORIGINS, createApnsSender } from './apns.mjs';
import { createFcmSender, FCM_ORIGIN } from './fcm.mjs';
import { extractBearerToken, readJsonBody, resolveClientIp, sendJson } from './http.mjs';
import { deriveGrantKey, isB64Url, macMatches, openGrantWithAny, ReplayGuard, revokeMessage, RevokedGrants, sealGrant, validateGrantRequest, wakeMessage } from './pushGrant.mjs';
import { createWebhookSender } from './pushHook.mjs';
import { loadPushSecrets } from './pushSecrets.mjs';
import { PersistentRevokedGrants } from './revokedStore.mjs';
import { SlidingWindowStore } from './rateLimit.mjs';

export const ALERT_TEXT = Object.freeze({ zh: '电脑上有事等你处理', en: 'Something on your computer needs you' });
const WAKE_KEYS = new Set(['grant', 'ts', 'nonce', 'kind', 'envelope', 'collapseId', 'ttlSeconds', 'live', 'mac']);
const LIVE_KEYS = new Set(['event', 'timestamp', 'staleDate', 'dismissalDate', 'relevanceScore', 'priority', 'alert']);
const WAKE_KINDS = new Set(['alert', 'update', 'live', 'la-update', 'la-end']);
const DESKTOP_ID = /^[A-Za-z0-9_-]{8,128}$/;
const REVOKE_KEYS = new Set(['grant', 'ts', 'nonce', 'mac']);
const ROUTES = new Set(['/v1/push/grant', '/v1/wake', '/v1/push/revoke']);

function validEnvelope(envelope) {
  if (!envelope || typeof envelope !== 'object' || Array.isArray(envelope) || Object.keys(envelope).length !== 4) {
    return false;
  }
  return envelope.v === 1 && typeof envelope.d === 'string' && DESKTOP_ID.test(envelope.d) && isB64Url(envelope.n, 16, 16) && isB64Url(envelope.c, 24, 3300);
}

function validateLive(live, kind) {
  if (!live || typeof live !== 'object' || Array.isArray(live) || Object.keys(live).some((key) => !LIVE_KEYS.has(key))) {
    return null;
  }
  const expectedEvent = kind === 'la-end' ? 'end' : 'update';
  if (live.event !== expectedEvent) {
    return null;
  }
  if (!Number.isSafeInteger(live.timestamp) || live.timestamp < 1) {
    return null;
  }
  if (live.staleDate !== undefined && (!Number.isSafeInteger(live.staleDate) || live.staleDate < 1)) {
    return null;
  }
  if (live.dismissalDate !== undefined && (!Number.isSafeInteger(live.dismissalDate) || live.dismissalDate < 1)) {
    return null;
  }
  if (live.relevanceScore !== undefined && (typeof live.relevanceScore !== 'number' || !Number.isFinite(live.relevanceScore) || live.relevanceScore < 0 || live.relevanceScore > 100)) {
    return null;
  }
  if (live.priority !== undefined && live.priority !== 5 && live.priority !== 10) {
    return null;
  }
  if (live.alert !== undefined && typeof live.alert !== 'boolean') {
    return null;
  }
  return {
    event: live.event,
    timestamp: live.timestamp,
    ...(live.staleDate !== undefined ? { staleDate: live.staleDate } : {}),
    ...(live.dismissalDate !== undefined ? { dismissalDate: live.dismissalDate } : {}),
    ...(live.relevanceScore !== undefined ? { relevanceScore: live.relevanceScore } : {}),
    ...(live.priority !== undefined ? { priority: live.priority } : {}),
    ...(live.alert ? { alert: true } : {}),
  };
}

function validateWake(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body) || Object.keys(body).some((key) => !WAKE_KEYS.has(key))) {
    return null;
  }
  const { grant, ts, nonce, kind, envelope, collapseId, ttlSeconds, live, mac } = body;
  if (typeof grant !== 'string' || !Number.isSafeInteger(ts) || !isB64Url(nonce, 16, 43) || !isB64Url(mac, 43, 43)) {
    return null;
  }
  if (!WAKE_KINDS.has(kind) || !validEnvelope(envelope)) {
    return null;
  }
  const isLa = kind === 'la-update' || kind === 'la-end';
  if (isLa && collapseId !== undefined) {
    return null;
  }
  if (collapseId !== undefined && !isB64Url(collapseId, 8, 64)) {
    return null;
  }
  if (!Number.isSafeInteger(ttlSeconds) || ttlSeconds < 1 || ttlSeconds > 86400) {
    return null;
  }
  const cleanLive = isLa ? validateLive(live, kind) : undefined;
  if (isLa && !cleanLive) {
    return null;
  }
  if (!isLa && live !== undefined) {
    return null;
  }
  return { grant, ts, nonce, kind, envelope: { v: 1, d: envelope.d, n: envelope.n, c: envelope.c }, collapseId, ttlSeconds, ...(cleanLive ? { live: cleanLive } : {}), mac };
}

function validateRevoke(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body) || Object.keys(body).some((key) => !REVOKE_KEYS.has(key))) {
    return null;
  }
  const { grant, ts, nonce, mac } = body;
  if (typeof grant !== 'string' || !Number.isSafeInteger(ts) || !isB64Url(nonce, 16, 43) || !isB64Url(mac, 43, 43)) {
    return null;
  }
  return { grant, ts, nonce, mac };
}

function deviceKey(claims) {
  return createHash('sha256').update(`${claims.p}\u0000${claims.t}`, 'utf8').digest('base64url');
}

export function createPushGateway({ config, env = process.env, authenticator, rateLimiter, metrics = null, origins = {}, fetchImpl = fetch, now = () => Date.now() }) {
  if (!config.pushEnabled) {
    return Object.freeze({ enabled: false, status: () => ({ enabled: false }), handles: (path) => ROUTES.has(path), handle: (req, res) => sendJson(res, 404, { ok: false, code: 'PUSH_DISABLED' }), close() {} });
  }

  const secrets = loadPushSecrets(env);
  const grantKey = deriveGrantKey(secrets.grantSecret);
  const openKeys = [grantKey, ...secrets.previousGrantSecrets.map(deriveGrantKey)];
  const webhook = config.pushWebhookUrl ? createWebhookSender({ url: config.pushWebhookUrl, secret: config.pushWebhookSecret, timeoutMs: config.pushTimeoutMs, fetchImpl }) : null;
  const apns = secrets.apns ? createApnsSender({ ...secrets.apns, origins: { ...APNS_ORIGINS, ...(origins.apns ?? {}) }, now }) : null;
  const fcm = secrets.fcm ? createFcmSender({ ...secrets.fcm, origin: origins.fcm ?? FCM_ORIGIN, tokenUri: origins.fcmToken ?? secrets.fcm.account.tokenUri, now, fetchImpl }) : null;
  if (!apns && !fcm && !webhook) {
    throw new Error('FUYU_PUSH_ENABLED is on but no APNs, FCM or webhook sender is configured');
  }

  const replay = new ReplayGuard();
  const revoked = config.pushRevokedFile ? new PersistentRevokedGrants(config.pushRevokedFile, { now, onError: () => metrics?.inc('revoked_store_error') }) : new RevokedGrants();
  const ipGrants = new SlidingWindowStore(config.rateLimitWindowMs);
  const devices = new SlidingWindowStore(config.rateLimitWindowMs);
  const devicesDaily = new SlidingWindowStore(86_400_000);
  const rooms = new SlidingWindowStore(config.rateLimitWindowMs);
  const liveDevicesWindow = new SlidingWindowStore(config.rateLimitWindowMs);
  const liveRoomsWindow = new SlidingWindowStore(config.rateLimitWindowMs);
  const liveHourly = new SlidingWindowStore(3_600_000);
  const sweepTimer = setInterval(() => {
    const at = now();
    replay.sweep(at);
    revoked.sweep(at);
    ipGrants.sweep(at);
    devices.sweep(at);
    devicesDaily.sweep(at);
    rooms.sweep(at);
    liveDevicesWindow.sweep(at);
    liveRoomsWindow.sweep(at);
    liveHourly.sweep(at);
  }, Math.min(config.rateLimitWindowMs, 60_000));
  sweepTimer.unref();

  const retryAfter = Math.ceil(config.rateLimitWindowMs / 1000);
  const senderFor = (platform) => (platform === 'apns' ? apns : platform === 'fcm' ? fcm : null) ?? webhook;

  async function authorize(req, scope) {
    const accessCode = typeof req.headers['x-fuyu-access-code'] === 'string' ? req.headers['x-fuyu-access-code'] : '';
    return authenticator.verify({ role: 'desktop', scope, accessCode, authToken: extractBearerToken(req.headers.authorization) });
  }

  function openClaims(grant, at) {
    const opened = openGrantWithAny(openKeys, grant);
    if (!opened) {
      return { error: 'GRANT_INVALID' };
    }
    const { claims } = opened;
    if (opened.previous) {
      metrics?.inc('grant_previous_key');
    }
    if (claims.exp <= at) {
      return { error: 'GRANT_EXPIRED' };
    }
    if (revoked.has(claims.id)) {
      return { error: 'GRANT_REVOKED' };
    }
    return { claims };
  }

  async function handleGrant(res, body) {
    const validated = validateGrantRequest(body);
    if (!validated.ok) {
      sendJson(res, 400, { ok: false, code: validated.code });
      return;
    }
    if (!senderFor(validated.value.platform)) {
      sendJson(res, 400, { ok: false, code: 'PLATFORM_DISABLED' });
      return;
    }
    const { grant, claims } = sealGrant(grantKey, validated.value, config.pushGrantTtlDays * 86_400_000, now());
    sendJson(res, 200, { ok: true, grant, expiresAt: claims.exp });
  }

  async function handleWake(res, body) {
    const wake = validateWake(body);
    if (!wake) {
      sendJson(res, 400, { ok: false, code: 'INVALID_BODY' });
      return;
    }
    const at = now();
    const { claims, error } = openClaims(wake.grant, at);
    if (error) {
      sendJson(res, error === 'GRANT_REVOKED' ? 410 : 401, { ok: false, code: error });
      return;
    }
    const isLaKind = wake.kind === 'la-update' || wake.kind === 'la-end';
    const isLaGrant = claims.u === 'la';
    if (isLaKind !== isLaGrant) {
      sendJson(res, 403, { ok: false, code: 'GRANT_PURPOSE_MISMATCH' });
      return;
    }
    if (wake.kind === 'live' && claims.p !== 'fcm') {
      sendJson(res, 400, { ok: false, code: 'INVALID_BODY' });
      return;
    }
    if (!macMatches(claims.w, wakeMessage(wake), wake.mac)) {
      sendJson(res, 401, { ok: false, code: 'BAD_SIGNATURE' });
      return;
    }
    const replayed = replay.check(claims.id, wake.nonce, wake.ts, at);
    if (replayed) {
      sendJson(res, replayed === 'BUSY' ? 503 : replayed === 'REPLAY' ? 409 : 401, { ok: false, code: replayed });
      return;
    }
    const device = deviceKey(claims);
    const isLiveKind = isLaKind || wake.kind === 'live';
    const limited = isLiveKind
      ? (!liveDevicesWindow.consume(device, 1, config.maxPushPerDevicePerWindow, at)
          ? 'push_live_device_rate'
          : !liveRoomsWindow.consume(claims.r, 1, config.maxPushPerRoomPerWindow, at)
            ? 'push_live_room_rate'
            : config.maxLivePerDevicePerHour > 0 && !liveHourly.consume(device, 1, config.maxLivePerDevicePerHour, at)
              ? 'push_live_hourly'
              : null)
      : (!devices.consume(device, 1, config.maxPushPerDevicePerWindow, at)
          ? 'push_device_rate'
          : !rooms.consume(claims.r, 1, config.maxPushPerRoomPerWindow, at)
            ? 'push_room_rate'
            : config.maxPushPerDevicePerDay > 0 && !devicesDaily.consume(device, 1, config.maxPushPerDevicePerDay, at)
              ? 'push_device_daily'
              : null);
    if (limited) {
      metrics?.reject(limited);
      res.setHeader('retry-after', String(retryAfter));
      sendJson(res, 429, { ok: false, code: 'RATE_LIMITED', retryAfter });
      return;
    }
    const sender = senderFor(claims.p);
    if (!sender) {
      sendJson(res, 503, { ok: false, code: 'PLATFORM_DISABLED' });
      return;
    }
    const message = { platform: claims.p, token: claims.t, environment: claims.e, kind: wake.kind, envelope: wake.envelope, collapseId: wake.collapseId, ttlSeconds: wake.ttlSeconds, ...(wake.live ? { live: wake.live } : {}) };
    const result = await sender.send(message, ALERT_TEXT[claims.l] ?? ALERT_TEXT.en);
    metrics?.pushResult(claims.p, result.ok ? 'sent' : result.gone ? 'gone' : 'failed');
    if (result.ok) {
      sendJson(res, 202, { ok: true });
    } else if (result.gone) {
      revoked.add(claims, at);
      sendJson(res, 410, { ok: false, code: 'TOKEN_GONE' });
    } else {
      sendJson(res, result.retryable ? 503 : 502, { ok: false, code: 'PUSH_FAILED', retryable: Boolean(result.retryable) });
    }
  }

  async function handleRevoke(res, body) {
    const request = validateRevoke(body);
    if (!request) {
      sendJson(res, 400, { ok: false, code: 'INVALID_BODY' });
      return;
    }
    const at = now();
    const { claims, error } = openClaims(request.grant, at);
    if (error) {
      sendJson(res, 200, { ok: true });
      return;
    }
    if (!macMatches(claims.w, revokeMessage(request), request.mac)) {
      sendJson(res, 401, { ok: false, code: 'BAD_SIGNATURE' });
      return;
    }
    const replayed = replay.check(claims.id, request.nonce, request.ts, at);
    if (replayed && replayed !== 'REPLAY') {
      sendJson(res, 401, { ok: false, code: replayed });
      return;
    }
    revoked.add(claims, at);
    sendJson(res, 200, { ok: true });
  }

  async function handle(req, res, pathname) {
    const ip = resolveClientIp(req, config.trustProxy, { official: config.official, proxyHops: config.proxyHops, trustedProxies: config.trustedProxies });
    const allowed = pathname === '/v1/push/grant' ? ipGrants.consume(ip, 1, config.maxPushGrantsPerWindow, now()) : rateLimiter.allowWake(ip);
    if (!allowed) {
      metrics?.reject('push_ip_rate');
      res.setHeader('retry-after', String(retryAfter));
      sendJson(res, 429, { ok: false, code: 'RATE_LIMITED', retryAfter });
      return;
    }
    const auth = await authorize(req, pathname === '/v1/push/grant' ? 'push' : 'wake');
    if (!auth.allowed) {
      sendJson(res, auth.statusCode, { ok: false, code: 'AUTH_FAILED' });
      return;
    }
    const body = await readJsonBody(req);
    if (!body.ok) {
      sendJson(res, body.statusCode, { ok: false, code: body.code });
      return;
    }
    if (pathname === '/v1/push/grant') {
      await handleGrant(res, body.value);
    } else if (pathname === '/v1/wake') {
      await handleWake(res, body.value);
    } else {
      await handleRevoke(res, body.value);
    }
  }

  function close() {
    clearInterval(sweepTimer);
    replay.clear();
    revoked.clear();
    apns?.close();
    fcm?.close();
  }

  const status = () => ({ enabled: true, apns: Boolean(apns), fcm: Boolean(fcm), webhook: Boolean(webhook), ...(config.pushRevokedFile ? { revokedPersisted: revoked.healthy } : {}), ...(secrets.previousGrantSecrets.length > 0 ? { rotating: true } : {}) });
  return Object.freeze({ enabled: true, status, handles: (path) => ROUTES.has(path), handle, close });
}
