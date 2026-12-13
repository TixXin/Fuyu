import { createPrivateKey, sign } from 'node:crypto';

export const FCM_ORIGIN = 'https://fcm.googleapis.com';
const FCM_SCOPE = 'https://www.googleapis.com/auth/firebase.messaging';
const B64 = (value) => Buffer.from(value).toString('base64url');

export function loadServiceAccount(text) {
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error('FCM service account is not valid JSON');
  }
  if (!parsed || typeof parsed.client_email !== 'string' || typeof parsed.private_key !== 'string') {
    throw new Error('FCM service account is missing client_email or private_key');
  }
  let key;
  try {
    key = createPrivateKey({ key: parsed.private_key, format: 'pem' });
  } catch {
    throw new Error('FCM service account private_key is not a PEM private key');
  }
  const tokenUri = typeof parsed.token_uri === 'string' && parsed.token_uri.startsWith('https://') ? parsed.token_uri : 'https://oauth2.googleapis.com/token';
  return { clientEmail: parsed.client_email, key, tokenUri, projectId: typeof parsed.project_id === 'string' ? parsed.project_id : '' };
}

export function signGoogleAssertion({ clientEmail, key, tokenUri }, nowMs = Date.now()) {
  const iat = Math.floor(nowMs / 1000);
  const header = B64(JSON.stringify({ alg: 'RS256', typ: 'JWT' }));
  const claims = B64(JSON.stringify({ iss: clientEmail, scope: FCM_SCOPE, aud: tokenUri, iat, exp: iat + 3600 }));
  const signature = sign('sha256', Buffer.from(`${header}.${claims}`), key);
  return `${header}.${claims}.${signature.toString('base64url')}`;
}

export function fcmMessage(message) {
  const android = { priority: message.kind === 'update' ? 'NORMAL' : 'HIGH', ttl: `${message.ttlSeconds}s` };
  if (message.collapseId) {
    android.collapse_key = message.collapseId;
  }
  return { message: { token: message.token, android, data: { fuyu: JSON.stringify(message.envelope) } } };
}

export function createFcmSender({ account, projectId, origin = FCM_ORIGIN, tokenUri = account.tokenUri, timeoutMs = 10_000, now = () => Date.now(), fetchImpl = fetch }) {
  let cached = null;

  async function accessToken(force = false) {
    if (!force && cached && cached.expiresAt > now()) {
      return cached.token;
    }
    const assertion = signGoogleAssertion({ ...account, tokenUri }, now());
    const response = await fetchImpl(tokenUri, {
      method: 'POST',
      headers: { 'content-type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({ grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer', assertion }).toString(),
      signal: AbortSignal.timeout(timeoutMs),
    });
    if (!response.ok) {
      throw new Error('fcm oauth failed');
    }
    const body = await response.json();
    if (typeof body.access_token !== 'string') {
      throw new Error('fcm oauth failed');
    }
    const lifetime = Number.isFinite(body.expires_in) ? body.expires_in : 3600;
    cached = { token: body.access_token, expiresAt: now() + Math.max(60, lifetime - 300) * 1000 };
    return cached.token;
  }

  async function post(message, token) {
    const response = await fetchImpl(`${origin}/v1/projects/${encodeURIComponent(projectId)}/messages:send`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
      body: JSON.stringify(fcmMessage(message)),
      signal: AbortSignal.timeout(timeoutMs),
    });
    let body = null;
    try {
      body = await response.json();
    } catch {
      body = null;
    }
    return { status: response.status, body };
  }

  async function send(message) {
    try {
      let result = await post(message, await accessToken());
      if (result.status === 401) {
        result = await post(message, await accessToken(true));
      }
      return classifyFcm(result);
    } catch {
      return { ok: false, retryable: true, status: 0 };
    }
  }

  return Object.freeze({ send, close() {} });
}

export function classifyFcm({ status, body }) {
  if (status >= 200 && status < 300) {
    return { ok: true };
  }
  const details = Array.isArray(body?.error?.details) ? body.error.details : [];
  const codes = details.map((item) => item?.errorCode).filter((code) => typeof code === 'string');
  const message = typeof body?.error?.message === 'string' ? body.error.message : '';
  if (status === 404 || codes.includes('UNREGISTERED') || (status === 400 && /registration token/i.test(message))) {
    return { ok: false, gone: true };
  }
  const retryable = status === 0 || status === 429 || status >= 500 || codes.includes('UNAVAILABLE') || codes.includes('QUOTA_EXCEEDED');
  return { ok: false, retryable, status };
}
