import { isOpaqueBase64 } from './protocol.mjs';

const ALLOWED_PLATFORMS = new Set(['apns', 'fcm', 'webpush']);
const ALLOWED_WAKE_KEYS = new Set(['wakeToken', 'platform', 'ciphertext', 'ttlSeconds']);
const TOKEN_PATTERN = /^[A-Za-z0-9._:@+/=-]{8,512}$/;

export function validateWakePayload(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return { ok: false, code: 'INVALID_BODY', message: 'wake body must be a json object' };
  }
  for (const key of Object.keys(body)) {
    if (!ALLOWED_WAKE_KEYS.has(key)) {
      return { ok: false, code: 'UNEXPECTED_FIELD', message: 'only opaque wake fields are accepted' };
    }
  }
  if (typeof body.wakeToken !== 'string' || !TOKEN_PATTERN.test(body.wakeToken)) {
    return { ok: false, code: 'INVALID_WAKE_TOKEN', message: 'invalid wakeToken format' };
  }
  if (!ALLOWED_PLATFORMS.has(body.platform)) {
    return { ok: false, code: 'INVALID_PLATFORM', message: 'platform must be apns, fcm, or webpush' };
  }
  if (!isOpaqueBase64(body.ciphertext, 16, 4096)) {
    return { ok: false, code: 'INVALID_CIPHERTEXT', message: 'ciphertext must be opaque base64 (16-4096 chars)' };
  }
  let ttlSeconds = 300;
  if (body.ttlSeconds !== undefined) {
    if (!Number.isSafeInteger(body.ttlSeconds) || body.ttlSeconds < 1 || body.ttlSeconds > 86400) {
      return { ok: false, code: 'INVALID_TTL', message: 'ttlSeconds must be 1-86400' };
    }
    ttlSeconds = body.ttlSeconds;
  }

  return {
    ok: true,
    value: {
      wakeToken: body.wakeToken,
      platform: body.platform,
      ciphertext: body.ciphertext,
      ttlSeconds,
    },
  };
}

export function createPushDispatcher(config, customSender = null) {
  const hasCustom = typeof customSender === 'function';
  const enabled = hasCustom || Boolean(config.pushWebhookUrl);

  async function dispatch(payload, meta = {}) {
    if (!enabled) {
      return { ok: false, statusCode: 404, code: 'PUSH_DISABLED', message: 'push wake channel disabled' };
    }
    if (hasCustom) {
      try {
        const res = await customSender(payload, meta);
        if (res === false || (res && res.ok === false)) {
          return { ok: false, statusCode: 502, code: 'PUSH_FAILED', message: 'push hook rejected wake' };
        }
        return { ok: true, statusCode: 202 };
      } catch {
        return { ok: false, statusCode: 502, code: 'PUSH_ERROR', message: 'push hook failed' };
      }
    }

    const headers = { 'content-type': 'application/json' };
    if (config.pushWebhookSecret) {
      headers.authorization = `Bearer ${config.pushWebhookSecret}`;
    }
    try {
      const response = await fetch(config.pushWebhookUrl, {
        method: 'POST',
        headers,
        body: JSON.stringify({ ...payload, tier: meta.tier ?? 'self-hosted' }),
        signal: AbortSignal.timeout(config.pushTimeoutMs),
      });
      if (!response.ok) {
        return { ok: false, statusCode: 502, code: 'PUSH_UPSTREAM_ERROR', message: 'push upstream returned error' };
      }
      return { ok: true, statusCode: 202 };
    } catch {
      return { ok: false, statusCode: 503, code: 'PUSH_UNAVAILABLE', message: 'push upstream unavailable' };
    }
  }

  return Object.freeze({ enabled, dispatch });
}
