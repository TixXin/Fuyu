import { DIRECTION, SecureChannel, openFrame, sealFrame } from "./channel.mjs";
import { aesOpen, aesSeal, deriveHelloKey, deriveSessionKeys, ecdh, exportPublicKey, generateKeyPair, randomBytes } from "./crypto.mjs";
import { concatBytes, decodeJson, encodeJson, fromBase64Url, fromUtf8, toBase64Url, utf8 } from "./encoding.mjs";

export const HELLO_ALG = "ecdh-p256-aes256gcm";
export const MAX_CLOCK_SKEW_MS = 10 * 60 * 1000;
const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;

export class HandshakeError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "HandshakeError";
    this.code = code;
  }
}

function helloData(kind, aad) {
  return utf8(`fuyu-mobile/1|${kind}|${aad}`);
}

function readHeader(envelope) {
  if (!envelope || envelope.type !== "cipher" || typeof envelope.aad !== "string") throw new HandshakeError("BAD_FRAME", "handshake frame needs a header");
  let header;
  try {
    header = decodeJson(envelope.aad);
  } catch {
    throw new HandshakeError("BAD_FRAME", "handshake header is not json");
  }
  if (!header || header.v !== 1 || typeof header.k !== "string") throw new HandshakeError("BAD_FRAME", "unknown handshake header");
  return header;
}

export function handshakeKind(envelope) {
  try {
    return readHeader(envelope).k;
  } catch {
    return null;
  }
}

export async function createHello({ identity, desktop, deviceId, deviceName, pairingToken, request = false, pairCommit, now = Date.now() }) {
  if (!ID_PATTERN.test(deviceId ?? "")) throw new HandshakeError("BAD_DEVICE", "deviceId must be 8-128 url-safe characters");
  const eph = await generateKeyPair();
  const ephPublic = await exportPublicKey(eph.publicKey);
  const helloKey = await deriveHelloKey(await ecdh(eph.privateKey, desktop.publicKey));
  const nonce = randomBytes(16);
  const aad = encodeJson({ v: 1, k: "hello", e: ephPublic, d: deviceId });
  const payload = { name: String(deviceName ?? "").slice(0, 64), pub: identity.publicKey, n: toBase64Url(nonce), ts: now };
  if (pairingToken) payload.token = pairingToken;
  else if (pairCommit) {
    payload.req = 2;
    payload.pc = pairCommit;
  } else if (request) payload.req = 1;
  const iv = randomBytes(12);
  const data = await aesSeal(helloKey, iv, utf8(JSON.stringify(payload)), helloData("hello", aad));
  const envelope = { type: "cipher", alg: HELLO_ALG, iv: toBase64Url(iv), data: toBase64Url(data), aad };
  if (desktop.id) envelope.to = desktop.id;
  return { envelope, state: { eph, nonce, helloKey, identity, desktopPublicKey: desktop.publicKey, deviceId } };
}

export async function finishHello(state, envelope) {
  const header = readHeader(envelope);
  if (header.k === "denied") {
    let reason = "denied";
    try {
      const plain = await aesOpen(state.helloKey, fromBase64Url(envelope.iv), fromBase64Url(envelope.data), helloData("denied", envelope.aad));
      reason = JSON.parse(fromUtf8(plain)).reason ?? reason;
    } catch {
      throw new HandshakeError("BAD_FRAME", "denial failed authentication");
    }
    throw new HandshakeError("DENIED", reason);
  }
  if (header.k !== "welcome" || typeof header.e !== "string" || typeof header.n !== "string") throw new HandshakeError("BAD_FRAME", "expected a welcome frame");
  const [dh1, dh2, dh3] = await Promise.all([
    ecdh(state.eph.privateKey, header.e),
    ecdh(state.eph.privateKey, state.desktopPublicKey),
    ecdh(state.identity.keys.privateKey, header.e),
  ]);
  const keys = await deriveSessionKeys([dh1, dh2, dh3], concatBytes(state.nonce, fromBase64Url(header.n)));
  let welcome;
  try {
    welcome = await openFrame(keys.toMobile, DIRECTION.toMobile, envelope);
  } catch {
    throw new HandshakeError("BAD_WELCOME", "welcome failed authentication");
  }
  const channel = new SecureChannel({
    sendKey: keys.toDesktop,
    recvKey: keys.toMobile,
    sendDirection: DIRECTION.toDesktop,
    recvDirection: DIRECTION.toMobile,
    lastRecvSeq: envelope.seq,
  });
  return { channel, welcome };
}

async function denial(helloKey, reason, to) {
  const aad = encodeJson({ v: 1, k: "denied" });
  const iv = randomBytes(12);
  const data = await aesSeal(helloKey, iv, utf8(JSON.stringify({ reason })), helloData("denied", aad));
  const envelope = { type: "cipher", alg: HELLO_ALG, iv: toBase64Url(iv), data: toBase64Url(data), aad };
  if (to) envelope.to = to;
  return envelope;
}

function readHelloPayload(payload, now, maxSkewMs) {
  if (!payload || typeof payload.pub !== "string" || typeof payload.n !== "string" || !Number.isFinite(payload.ts)) {
    throw new HandshakeError("BAD_HELLO", "hello payload is incomplete");
  }
  if (fromBase64Url(payload.n).length !== 16) throw new HandshakeError("BAD_HELLO", "hello nonce must be 16 bytes");
  if (Math.abs(now - payload.ts) > maxSkewMs) throw new HandshakeError("STALE", "hello timestamp is outside the allowed window");
  if (payload.token !== undefined && typeof payload.token !== "string") throw new HandshakeError("BAD_HELLO", "pairing token must be text");
  const request = payload.req === 1 || payload.req === 2 ? payload.req : 0;
  const pairCommit = typeof payload.pc === "string" && payload.pc.length <= 64 ? payload.pc : undefined;
  return { publicKey: payload.pub, nonce: payload.n, name: typeof payload.name === "string" ? payload.name.slice(0, 64) : "", token: payload.token, request, ...(pairCommit ? { pairCommit } : {}) };
}

export async function acceptHello({ identity, envelope, authorize, welcome = {}, now = Date.now(), maxSkewMs = MAX_CLOCK_SKEW_MS }) {
  const header = readHeader(envelope);
  if (header.k !== "hello" || typeof header.e !== "string" || !ID_PATTERN.test(header.d ?? "")) throw new HandshakeError("BAD_FRAME", "expected a hello frame");
  const helloKey = await deriveHelloKey(await ecdh(identity.keys.privateKey, header.e));
  let payload;
  try {
    const plain = await aesOpen(helloKey, fromBase64Url(envelope.iv), fromBase64Url(envelope.data), helloData("hello", envelope.aad));
    payload = JSON.parse(fromUtf8(plain));
  } catch {
    throw new HandshakeError("BAD_HELLO", "hello failed authentication");
  }
  const hello = readHelloPayload(payload, now, maxSkewMs);
  const decision = await authorize({ deviceId: header.d, ...hello });
  if (!decision?.ok) {
    return { ok: false, deviceId: header.d, reason: decision?.reason ?? "denied", reply: await denial(helloKey, decision?.reason ?? "denied", header.d) };
  }
  const eph = await generateKeyPair();
  const nonce = randomBytes(16);
  const [dh1, dh2, dh3] = await Promise.all([
    ecdh(eph.privateKey, header.e),
    ecdh(identity.keys.privateKey, header.e),
    ecdh(eph.privateKey, hello.publicKey),
  ]);
  const keys = await deriveSessionKeys([dh1, dh2, dh3], concatBytes(fromBase64Url(hello.nonce), nonce));
  const aad = encodeJson({ v: 1, k: "welcome", e: await exportPublicKey(eph.publicKey), n: toBase64Url(nonce) });
  const body = typeof welcome === "function" ? welcome(decision) : welcome;
  const reply = await sealFrame(keys.toMobile, DIRECTION.toMobile, 0, { t: "welcome", ...body }, { aad, to: header.d });
  const channel = new SecureChannel({
    sendKey: keys.toMobile,
    recvKey: keys.toDesktop,
    sendDirection: DIRECTION.toMobile,
    recvDirection: DIRECTION.toDesktop,
    nextSendSeq: 1,
  });
  return { ok: true, deviceId: header.d, device: decision.device, pending: decision.pending, joining: decision.joining, publicKey: hello.publicKey, name: hello.name, channel, reply };
}
