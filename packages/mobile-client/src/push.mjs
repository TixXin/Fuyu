import { aesOpen, aesSeal, ecdh, hkdf, importAesKey, randomBytes } from "./crypto.mjs";
import { fromBase64Url, fromUtf8, toBase64Url, utf8 } from "./encoding.mjs";

export const PUSH_VERSION = 1;
export const PUSH_MAX_PLAINTEXT_BYTES = 2400;
export const PUSH_MAX_AGE_MS = 24 * 60 * 60 * 1000;
export const PUSH_MAX_SKEW_MS = 10 * 60 * 1000;
export const PUSH_SEEN_LIMIT = 512;
export const PUSH_TITLE_LIMIT = 80;
export const PUSH_BODY_LIMIT = 240;

const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;
const NOTICE_ID_PATTERN = /^[A-Za-z0-9_-]{8,64}$/;
const NONCE_BYTES = 12;
const TAG_BYTES = 16;

export class PushError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "PushError";
    this.code = code;
  }
}

export async function derivePushKey(privateKey, peerPublicKey) {
  return hkdf(await ecdh(privateKey, peerPublicKey), new Uint8Array(0), "fuyu-mobile/v1 push", 32);
}

function pushData(desktopId, deviceId) {
  return utf8(`fuyu-push/1|${desktopId}|${deviceId}`);
}

function readPayload(value) {
  if (!value || typeof value !== "object") throw new PushError("BAD_PAYLOAD", "push payload must be an object");
  if (!NOTICE_ID_PATTERN.test(value.id ?? "")) throw new PushError("BAD_PAYLOAD", "push id must be 8-64 url-safe characters");
  if (!Number.isFinite(value.ts)) throw new PushError("BAD_PAYLOAD", "push payload needs a timestamp");
  for (const [field, limit] of [["kind", 32], ["title", PUSH_TITLE_LIMIT], ["body", PUSH_BODY_LIMIT]]) {
    const text = value[field];
    if (typeof text !== "string" || !text || [...text].length > limit) throw new PushError("BAD_PAYLOAD", `push ${field} must be 1-${limit} characters`);
  }
  return value;
}

export async function sealPush({ key, desktopId, deviceId, payload, nonce = randomBytes(NONCE_BYTES) }) {
  if (!ID_PATTERN.test(desktopId ?? "") || !ID_PATTERN.test(deviceId ?? "")) throw new PushError("BAD_TARGET", "desktopId and deviceId are required");
  if (nonce.length !== NONCE_BYTES) throw new PushError("BAD_TARGET", "push nonce must be 12 bytes");
  const plain = utf8(JSON.stringify(readPayload(payload)));
  if (plain.length > PUSH_MAX_PLAINTEXT_BYTES) throw new PushError("TOO_LARGE", "push payload is too large");
  const sealed = await aesSeal(await importAesKey(key), nonce, plain, pushData(desktopId, deviceId));
  return { v: PUSH_VERSION, d: desktopId, n: toBase64Url(nonce), c: toBase64Url(sealed) };
}

export async function openPush({ key, deviceId, envelope }) {
  if (!envelope || envelope.v !== PUSH_VERSION) throw new PushError("VERSION", "unknown push version");
  if (typeof envelope.d !== "string" || typeof envelope.n !== "string" || typeof envelope.c !== "string") throw new PushError("BAD_FRAME", "push envelope is incomplete");
  let plain;
  try {
    const nonce = fromBase64Url(envelope.n);
    const sealed = fromBase64Url(envelope.c);
    if (nonce.length !== NONCE_BYTES || sealed.length <= TAG_BYTES) throw new Error("bad lengths");
    plain = await aesOpen(await importAesKey(key), nonce, sealed, pushData(envelope.d, deviceId));
  } catch {
    throw new PushError("DECRYPT", "push failed authentication");
  }
  let payload;
  try {
    payload = JSON.parse(fromUtf8(plain));
  } catch {
    throw new PushError("BAD_PAYLOAD", "push payload is not json");
  }
  return readPayload(payload);
}

function seenAt(entry, fallback) {
  return typeof entry === "string" ? { id: entry, at: fallback } : entry;
}

export function judgePush(payload, { now = Date.now(), seen = [] } = {}) {
  if (now - payload.ts > PUSH_MAX_AGE_MS || payload.ts - now > PUSH_MAX_SKEW_MS) return "stale";
  return seen.some((entry) => {
    const { id, at } = seenAt(entry, now);
    return id === payload.id && now - at <= PUSH_MAX_AGE_MS;
  })
    ? "replay"
    : "fresh";
}

export function rememberPush(seen, id, now = Date.now()) {
  const kept = seen.map((entry) => seenAt(entry, now)).filter((entry) => entry.id !== id && now - entry.at <= PUSH_MAX_AGE_MS);
  return [...kept, { id, at: now }].slice(-PUSH_SEEN_LIMIT);
}
