import { concatBytes, fromBase64Url, toBase64Url, utf8 } from "./encoding.mjs";

const CURVE = { name: "ECDH", namedCurve: "P-256" };
const PUBLIC_KEY_BYTES = 65;

function subtle() {
  const api = globalThis.crypto?.subtle;
  if (!api) throw new Error("WebCrypto subtle API is not available");
  return api;
}

export function randomBytes(length) {
  const out = new Uint8Array(length);
  globalThis.crypto.getRandomValues(out);
  return out;
}

export async function generateKeyPair() {
  return subtle().generateKey(CURVE, true, ["deriveBits"]);
}

export async function exportPublicKey(publicKey) {
  return toBase64Url(new Uint8Array(await subtle().exportKey("raw", publicKey)));
}

export async function importPublicKey(text) {
  const raw = fromBase64Url(text);
  if (raw.length !== PUBLIC_KEY_BYTES || raw[0] !== 4) throw new Error("invalid P-256 public key");
  return subtle().importKey("raw", raw, CURVE, true, []);
}

export async function createIdentity() {
  const pair = await generateKeyPair();
  const privateJwk = await subtle().exportKey("jwk", pair.privateKey);
  return { publicKey: await exportPublicKey(pair.publicKey), privateJwk, keys: pair };
}

export async function loadIdentity(stored) {
  if (!stored || typeof stored.publicKey !== "string" || !stored.privateJwk) throw new Error("invalid stored identity");
  const privateKey = await subtle().importKey("jwk", stored.privateJwk, CURVE, true, ["deriveBits"]);
  const publicKey = await importPublicKey(stored.publicKey);
  return { publicKey: stored.publicKey, privateJwk: stored.privateJwk, keys: { privateKey, publicKey } };
}

export async function ecdh(privateKey, peerPublic) {
  const peer = typeof peerPublic === "string" ? await importPublicKey(peerPublic) : peerPublic;
  return new Uint8Array(await subtle().deriveBits({ name: "ECDH", public: peer }, privateKey, 256));
}

export async function hkdf(ikm, salt, info, length) {
  const base = await subtle().importKey("raw", ikm, "HKDF", false, ["deriveBits"]);
  const bits = await subtle().deriveBits({ name: "HKDF", hash: "SHA-256", salt, info: utf8(info) }, base, length * 8);
  return new Uint8Array(bits);
}

export async function importAesKey(raw) {
  return subtle().importKey("raw", raw, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
}

export async function aesSeal(key, iv, plaintext, additionalData) {
  const sealed = await subtle().encrypt({ name: "AES-GCM", iv, additionalData, tagLength: 128 }, key, plaintext);
  return new Uint8Array(sealed);
}

export async function aesOpen(key, iv, ciphertext, additionalData) {
  const opened = await subtle().decrypt({ name: "AES-GCM", iv, additionalData, tagLength: 128 }, key, ciphertext);
  return new Uint8Array(opened);
}

export async function sha256(bytes) {
  return new Uint8Array(await subtle().digest("SHA-256", bytes));
}

export async function fingerprint(publicKey) {
  const digest = await sha256(fromBase64Url(publicKey));
  const hex = [...digest.subarray(0, 10)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
  return hex.toUpperCase().match(/.{4}/g).join("-");
}

export async function deriveSessionKeys(parts, salt) {
  const material = await hkdf(concatBytes(...parts), salt, "fuyu-mobile/v1 session", 64);
  const [toDesktop, toMobile] = await Promise.all([importAesKey(material.subarray(0, 32)), importAesKey(material.subarray(32))]);
  return { toDesktop, toMobile };
}

export async function deriveHelloKey(shared) {
  return importAesKey(await hkdf(shared, new Uint8Array(0), "fuyu-mobile/v1 hello", 32));
}

export async function pairCheckCode(desktopPublicKey, phonePublicKey) {
  const digest = await sha256(utf8(`fuyu-pair-check/1|${desktopPublicKey}|${phonePublicKey}`));
  const value = ((digest[0] << 24) | (digest[1] << 16) | (digest[2] << 8) | digest[3]) >>> 0;
  return String(value % 1_000_000).padStart(6, "0");
}

export function timingSafeEqualText(a, b) {
  if (typeof a !== "string" || typeof b !== "string") return false;
  const left = utf8(a);
  const right = utf8(b);
  let diff = left.length ^ right.length;
  for (let i = 0; i < Math.max(left.length, right.length); i++) diff |= (left[i] ?? 0) ^ (right[i] ?? 0);
  return diff === 0;
}
