import { createHash, timingSafeEqual } from 'node:crypto';
import { CLOSE_CODE } from './protocol.mjs';

function sha256(value) {
  return createHash('sha256').update(String(value), 'utf8').digest();
}

export function timingSafeMatch(expected, actual) {
  if (typeof expected !== 'string' || typeof actual !== 'string' || expected.length === 0) {
    return false;
  }
  return timingSafeEqual(sha256(expected), sha256(actual));
}

function normalizeTierLimits(rawLimits) {
  if (!rawLimits || typeof rawLimits !== 'object') {
    return {};
  }
  const limits = {};
  if (Number.isSafeInteger(rawLimits.maxPeersPerRoom) && rawLimits.maxPeersPerRoom >= 2) {
    limits.maxPeersPerRoom = rawLimits.maxPeersPerRoom;
  }
  if (Number.isSafeInteger(rawLimits.maxFramesPerWindow) && rawLimits.maxFramesPerWindow >= 1) {
    limits.maxFramesPerWindow = rawLimits.maxFramesPerWindow;
  }
  if (Number.isSafeInteger(rawLimits.maxBytesPerWindow) && rawLimits.maxBytesPerWindow >= 1024) {
    limits.maxBytesPerWindow = rawLimits.maxBytesPerWindow;
  }
  return limits;
}

export function createAuthenticator(config, customVerifier = null) {
  const hasAccessCode = Boolean(config.accessCode);
  const hasWebhook = Boolean(config.authWebhookUrl);
  const hasCustom = typeof customVerifier === 'function';

  let mode = 'open';
  if (hasCustom) {
    mode = hasAccessCode ? 'access-code+custom' : 'custom';
  } else if (hasAccessCode && hasWebhook) {
    mode = 'access-code+webhook';
  } else if (hasWebhook) {
    mode = 'webhook';
  } else if (hasAccessCode) {
    mode = 'access-code';
  }

  async function verifyViaWebhook({ role, scope, authToken }) {
    const headers = { 'content-type': 'application/json' };
    if (config.authWebhookSecret) {
      headers.authorization = `Bearer ${config.authWebhookSecret}`;
    }
    let response;
    try {
      response = await fetch(config.authWebhookUrl, {
        method: 'POST',
        headers,
        body: JSON.stringify({ role, scope, token: authToken }),
        signal: AbortSignal.timeout(config.authTimeoutMs),
      });
    } catch {
      return {
        allowed: false,
        statusCode: 503,
        closeCode: CLOSE_CODE.UNAUTHORIZED,
        reason: 'auth service unavailable',
      };
    }

    if (!response.ok) {
      return {
        allowed: false,
        statusCode: response.status === 403 ? 403 : 401,
        closeCode: response.status === 403 ? CLOSE_CODE.FORBIDDEN : CLOSE_CODE.UNAUTHORIZED,
        reason: 'auth rejected',
      };
    }

    let body;
    try {
      body = await response.json();
    } catch {
      return {
        allowed: false,
        statusCode: 502,
        closeCode: CLOSE_CODE.UNAUTHORIZED,
        reason: 'invalid auth response',
      };
    }

    if (!body || body.allowed !== true) {
      return {
        allowed: false,
        statusCode: 403,
        closeCode: CLOSE_CODE.FORBIDDEN,
        reason: typeof body?.reason === 'string' ? body.reason.slice(0, 64) : 'membership required',
      };
    }

    return {
      allowed: true,
      tier: typeof body.tier === 'string' ? body.tier.slice(0, 32) : 'member',
      limits: normalizeTierLimits(body.limits),
    };
  }

  async function verify({ role = 'mobile', scope = 'ws', accessCode = '', authToken = '' }) {
    if (hasAccessCode && !timingSafeMatch(config.accessCode, accessCode)) {
      return {
        allowed: false,
        statusCode: 401,
        closeCode: CLOSE_CODE.UNAUTHORIZED,
        reason: 'invalid access code',
      };
    }

    if (hasCustom) {
      if (!authToken) {
        return {
          allowed: false,
          statusCode: 401,
          closeCode: CLOSE_CODE.UNAUTHORIZED,
          reason: 'auth token required',
        };
      }
      try {
        const res = await customVerifier({ role, scope, token: authToken });
        if (!res || res.allowed !== true) {
          return {
            allowed: false,
            statusCode: 403,
            closeCode: CLOSE_CODE.FORBIDDEN,
            reason: typeof res?.reason === 'string' ? res.reason.slice(0, 64) : 'auth rejected',
          };
        }
        return {
          allowed: true,
          tier: typeof res.tier === 'string' ? res.tier.slice(0, 32) : 'member',
          limits: normalizeTierLimits(res.limits),
        };
      } catch {
        return {
          allowed: false,
          statusCode: 503,
          closeCode: CLOSE_CODE.UNAUTHORIZED,
          reason: 'auth verifier error',
        };
      }
    }

    if (hasWebhook) {
      if (!authToken) {
        return {
          allowed: false,
          statusCode: 401,
          closeCode: CLOSE_CODE.UNAUTHORIZED,
          reason: 'auth token required',
        };
      }
      return verifyViaWebhook({ role, scope, authToken });
    }

    return {
      allowed: true,
      tier: 'self-hosted',
      limits: {},
    };
  }

  return Object.freeze({ mode, verify });
}
