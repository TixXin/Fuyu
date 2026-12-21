import { aesOpen, aesSeal, importAesKey, randomBytes } from "./crypto.mjs";
import { fromBase64Url, fromUtf8, toBase64Url, utf8 } from "./encoding.mjs";
import { PUSH_MAX_PLAINTEXT_BYTES, PUSH_VERSION, PushError } from "./push.mjs";

export const LIVE_STATES = Object.freeze(["working", "waiting", "question", "yourTurn", "done", "error"]);
export const LIVE_CATEGORIES = Object.freeze(["reading", "editing", "running", "searching", "thinking", "working"]);

const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;
const NONCE_BYTES = 12;
const TAG_BYTES = 16;

function livePushData(desktopId, deviceId) {
  return utf8(`fuyu-live/1|${desktopId}|${deviceId}`);
}

function readLivePayload(value) {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new PushError("BAD_PAYLOAD", "live payload must be an object");
  }
  if (!Number.isFinite(value.ts)) {
    throw new PushError("BAD_PAYLOAD", "live payload needs a timestamp");
  }
  if (!LIVE_STATES.includes(value.state)) {
    throw new PushError("BAD_PAYLOAD", "live payload has invalid state");
  }
  if (!LIVE_CATEGORIES.includes(value.category)) {
    throw new PushError("BAD_PAYLOAD", "live payload has invalid category");
  }
  if (typeof value.agent !== "string" || !value.agent || [...value.agent].length > 48) {
    throw new PushError("BAD_PAYLOAD", "live payload needs agent");
  }
  if (typeof value.computer !== "string" || !value.computer || [...value.computer].length > 64) {
    throw new PushError("BAD_PAYLOAD", "live payload needs computer");
  }
  if (!Number.isInteger(value.count) || value.count < 0 || value.count > 999) {
    throw new PushError("BAD_PAYLOAD", "live payload has invalid count");
  }
  if (!Number.isFinite(value.startedAt) || value.startedAt < 0) {
    throw new PushError("BAD_PAYLOAD", "live payload has invalid startedAt");
  }
  if (value.seq !== undefined && (!Number.isSafeInteger(value.seq) || value.seq < 0)) {
    throw new PushError("BAD_PAYLOAD", "live payload seq is invalid");
  }
  if (value.boot !== undefined && (typeof value.boot !== "string" || !value.boot || [...value.boot].length > 64)) {
    throw new PushError("BAD_PAYLOAD", "live payload boot is invalid");
  }
  if (value.title !== undefined && (typeof value.title !== "string" || [...value.title].length > 48)) {
    throw new PushError("BAD_PAYLOAD", "live payload title is invalid");
  }
  return value;
}

export async function sealLivePush({ key, desktopId, deviceId, payload, nonce = randomBytes(NONCE_BYTES) }) {
  if (!ID_PATTERN.test(desktopId ?? "") || !ID_PATTERN.test(deviceId ?? "")) {
    throw new PushError("BAD_TARGET", "desktopId and deviceId are required");
  }
  if (nonce.length !== NONCE_BYTES) {
    throw new PushError("BAD_TARGET", "push nonce must be 12 bytes");
  }
  const plain = utf8(JSON.stringify(readLivePayload(payload)));
  if (plain.length > PUSH_MAX_PLAINTEXT_BYTES) {
    throw new PushError("TOO_LARGE", "live payload is too large");
  }
  const sealed = await aesSeal(await importAesKey(key), nonce, plain, livePushData(desktopId, deviceId));
  return { v: PUSH_VERSION, d: desktopId, n: toBase64Url(nonce), c: toBase64Url(sealed) };
}

export async function openLivePush({ key, deviceId, envelope }) {
  if (!envelope || envelope.v !== PUSH_VERSION) throw new PushError("VERSION", "unknown push version");
  if (typeof envelope.d !== "string" || typeof envelope.n !== "string" || typeof envelope.c !== "string") {
    throw new PushError("BAD_FRAME", "push envelope is incomplete");
  }
  let plain;
  try {
    const nonce = fromBase64Url(envelope.n);
    const sealed = fromBase64Url(envelope.c);
    if (nonce.length !== NONCE_BYTES || sealed.length <= TAG_BYTES) throw new Error("bad lengths");
    plain = await aesOpen(await importAesKey(key), nonce, sealed, livePushData(envelope.d, deviceId));
  } catch {
    throw new PushError("DECRYPT", "push failed authentication");
  }
  let payload;
  try {
    payload = JSON.parse(fromUtf8(plain));
  } catch {
    throw new PushError("BAD_PAYLOAD", "push payload is not json");
  }
  return readLivePayload(payload);
}
