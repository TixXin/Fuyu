import { randomBytes } from "./crypto.mjs";
import { concatBytes, fromBase64Url, toBase64Url, utf8 } from "./encoding.mjs";

export const ROOM_V2_PREFIX = "r2-";
const ECDSA = { name: "ECDSA", namedCurve: "P-256" };
const keyCache = new Map();

function subtle() {
  return globalThis.crypto.subtle;
}

function unpackSecret(roomSecret) {
  const raw = fromBase64Url(roomSecret);
  if (raw.length !== 96) throw new Error("invalid roomSecret length");
  const d = raw.subarray(0, 32);
  const x = raw.subarray(32, 64);
  const y = raw.subarray(64, 96);
  const pkBytes = new Uint8Array(65);
  pkBytes[0] = 0x04;
  pkBytes.set(x, 1);
  pkBytes.set(y, 33);
  return { d, x, y, pkBytes, pk: toBase64Url(pkBytes) };
}

export function isProvedRoomId(roomId) {
  return typeof roomId === "string" && roomId.startsWith(ROOM_V2_PREFIX);
}

export async function createRoomSecret() {
  const pair = await subtle().generateKey(ECDSA, true, ["sign", "verify"]);
  const jwk = await subtle().exportKey("jwk", pair.privateKey);
  return toBase64Url(concatBytes(fromBase64Url(jwk.d), fromBase64Url(jwk.x), fromBase64Url(jwk.y)));
}

export async function deriveRoomId(roomSecret) {
  const { pkBytes } = unpackSecret(roomSecret);
  const digest = new Uint8Array(await subtle().digest("SHA-256", concatBytes(utf8("fuyu-room/v2|"), pkBytes)));
  return ROOM_V2_PREFIX + toBase64Url(digest).slice(0, 32);
}

export async function createRoomProof({ roomSecret, roomId, deviceId, now = Date.now(), nonce }) {
  const { d, x, y, pk } = unpackSecret(roomSecret);
  let keyPromise = keyCache.get(roomSecret);
  if (!keyPromise) {
    keyPromise = subtle().importKey(
      "jwk",
      { kty: "EC", crv: "P-256", d: toBase64Url(d), x: toBase64Url(x), y: toBase64Url(y), ext: false },
      ECDSA,
      false,
      ["sign"],
    );
    keyCache.set(roomSecret, keyPromise);
    if (keyCache.size > 32) keyCache.delete(keyCache.keys().next().value);
  }
  const privateKey = await keyPromise;
  const ts = now;
  const nonceText = nonce ?? toBase64Url(randomBytes(16));
  const message = utf8(`fuyu-room-proof/v2|${roomId}|${deviceId}|${ts}|${nonceText}`);
  const sig = new Uint8Array(await subtle().sign({ name: "ECDSA", hash: "SHA-256" }, privateKey, message));
  return { v: 2, pk, ts, nonce: nonceText, sig: toBase64Url(sig) };
}
