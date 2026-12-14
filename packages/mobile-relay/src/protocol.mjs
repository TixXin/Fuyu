export const PROTOCOL_VERSION = 1;

export const CLOSE_CODE = Object.freeze({
  NORMAL: 1000,
  GOING_AWAY: 1001,
  PROTOCOL_ERROR: 1002,
  MESSAGE_TOO_BIG: 1009,
  BAD_MESSAGE: 4400,
  UNAUTHORIZED: 4401,
  FORBIDDEN: 4403,
  HELLO_TIMEOUT: 4408,
  CONFLICT: 4409,
  IDLE: 4410,
  RATE_LIMITED: 4429,
  CAPACITY_EXCEEDED: 4453,
});

const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;
const OPAQUE_B64_PATTERN = /^[A-Za-z0-9+/=_-]+$/;
const ALLOWED_ROLES = new Set(['desktop', 'mobile']);
const ALLOWED_ALGS = new Set(['aes-256-gcm', 'xchacha20-poly1305', 'ecdh-p256-aes256gcm']);
const ALLOWED_CIPHER_KEYS = new Set(['type', 'to', 'iv', 'tag', 'data', 'aad', 'seq', 'alg']);

export function isValidIdentifier(value) {
  return typeof value === 'string' && ID_PATTERN.test(value);
}

export function isOpaqueBase64(value, minLen = 1, maxLen = 262_144) {
  return (
    typeof value === 'string' &&
    value.length >= minLen &&
    value.length <= maxLen &&
    OPAQUE_B64_PATTERN.test(value)
  );
}

export function parseJsonMessage(rawText) {
  let parsed;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    return { ok: false, code: 'INVALID_JSON', message: 'invalid json payload' };
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    return { ok: false, code: 'INVALID_OBJECT', message: 'payload must be a json object' };
  }
  if (typeof parsed.type !== 'string') {
    return { ok: false, code: 'MISSING_TYPE', message: 'message type is required' };
  }
  return { ok: true, value: parsed };
}

export function validateJoinMessage(msg) {
  if (msg.type !== 'join') {
    return { ok: false, code: 'JOIN_REQUIRED', message: 'first frame must be join' };
  }
  if (!isValidIdentifier(msg.roomId)) {
    return { ok: false, code: 'INVALID_ROOM', message: 'roomId must be 8-128 url-safe chars' };
  }
  if (!isValidIdentifier(msg.deviceId)) {
    return { ok: false, code: 'INVALID_DEVICE', message: 'deviceId must be 8-128 url-safe chars' };
  }
  if (!ALLOWED_ROLES.has(msg.role)) {
    return { ok: false, code: 'INVALID_ROLE', message: 'role must be desktop or mobile' };
  }
  if (msg.accessCode !== undefined && (typeof msg.accessCode !== 'string' || msg.accessCode.length > 256)) {
    return { ok: false, code: 'INVALID_ACCESS_CODE', message: 'invalid accessCode format' };
  }
  if (msg.authToken !== undefined && (typeof msg.authToken !== 'string' || msg.authToken.length > 4096)) {
    return { ok: false, code: 'INVALID_AUTH_TOKEN', message: 'invalid authToken format' };
  }
  if (msg.roomProof !== undefined && (!msg.roomProof || typeof msg.roomProof !== 'object' || Array.isArray(msg.roomProof))) {
    return { ok: false, code: 'INVALID_ROOM_PROOF', message: 'invalid roomProof format' };
  }
  return {
    ok: true,
    value: {
      roomId: msg.roomId,
      deviceId: msg.deviceId,
      role: msg.role,
      accessCode: msg.accessCode ?? '',
      authToken: msg.authToken ?? '',
      roomProof: msg.roomProof ?? null,
    },
  };
}

export function validateCipherEnvelope(msg, maxFrameBytes) {
  if (msg.type !== 'cipher') {
    return { ok: false, code: 'UNSUPPORTED_TYPE', message: 'only opaque cipher frames are relayed' };
  }
  for (const key of Object.keys(msg)) {
    if (!ALLOWED_CIPHER_KEYS.has(key)) {
      return { ok: false, code: 'UNEXPECTED_FIELD', message: 'unexpected field in cipher envelope' };
    }
  }
  if (msg.to !== undefined && !isValidIdentifier(msg.to)) {
    return { ok: false, code: 'INVALID_TARGET', message: 'target deviceId is invalid' };
  }
  if (!isOpaqueBase64(msg.iv, 8, 64)) {
    return { ok: false, code: 'INVALID_IV', message: 'iv must be opaque base64' };
  }
  if (msg.tag !== undefined && !isOpaqueBase64(msg.tag, 8, 64)) {
    return { ok: false, code: 'INVALID_TAG', message: 'tag must be opaque base64' };
  }
  if (!isOpaqueBase64(msg.data, 1, maxFrameBytes)) {
    return { ok: false, code: 'INVALID_CIPHERTEXT', message: 'data must be opaque base64 ciphertext' };
  }
  if (msg.aad !== undefined && !isOpaqueBase64(msg.aad, 1, 2048)) {
    return { ok: false, code: 'INVALID_AAD', message: 'aad must be opaque base64' };
  }
  if (msg.seq !== undefined && (!Number.isSafeInteger(msg.seq) || msg.seq < 0)) {
    return { ok: false, code: 'INVALID_SEQ', message: 'seq must be a non-negative integer' };
  }
  if (msg.alg !== undefined && !ALLOWED_ALGS.has(msg.alg)) {
    return { ok: false, code: 'INVALID_ALG', message: 'unsupported cipher algorithm label' };
  }

  const sanitized = {
    type: 'cipher',
    iv: msg.iv,
    data: msg.data,
  };
  if (msg.to !== undefined) {
    sanitized.to = msg.to;
  }
  if (msg.tag !== undefined) {
    sanitized.tag = msg.tag;
  }
  if (msg.aad !== undefined) {
    sanitized.aad = msg.aad;
  }
  if (msg.seq !== undefined) {
    sanitized.seq = msg.seq;
  }
  if (msg.alg !== undefined) {
    sanitized.alg = msg.alg;
  }
  return { ok: true, value: sanitized };
}
