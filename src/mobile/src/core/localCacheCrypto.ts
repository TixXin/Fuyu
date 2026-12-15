import { fromBase64Url, toBase64Url } from "./client.ts";

export const CACHE_ENVELOPE_VERSION = 1;
export const CACHE_ALG = "aes-256-gcm";
export const CACHE_DIR_NAME = "fuyu-cache-v1";
export const CACHE_KEY_PREFIX = "fuyu.cache.key.v1.";

const KEY_BYTES = 32;
const IV_BYTES = 12;
const HASH_HEX_LEN = 32;
const DIR_PATTERN = /^d-([0-9a-f]{32})$/;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

function subtleApi(): SubtleCrypto | null {
  return globalThis.crypto?.subtle ?? null;
}

export function utf8Bytes(text: string): Uint8Array<ArrayBuffer> {
  const encoded = encoder.encode(text);
  const out = new Uint8Array(new ArrayBuffer(encoded.byteLength));
  out.set(encoded);
  return out;
}

export function utf8ByteLength(text: string): number {
  return encoder.encode(text).byteLength;
}

export async function hashToken(input: string): Promise<string> {
  const subtle = subtleApi();
  if (!subtle) throw new Error("WebCrypto subtle API is not available");
  const digest = new Uint8Array(await subtle.digest("SHA-256", utf8Bytes(input)));
  let hex = "";
  for (let i = 0; i < digest.length && hex.length < HASH_HEX_LEN; i += 1) {
    hex += digest[i].toString(16).padStart(2, "0");
  }
  return hex.slice(0, HASH_HEX_LEN);
}

export async function desktopDirName(desktopId: string): Promise<string> {
  return `d-${await hashToken(`desktop|${desktopId}`)}`;
}

export async function desktopKeyName(desktopId: string): Promise<string> {
  return `${CACHE_KEY_PREFIX}${await hashToken(`desktop|${desktopId}`)}`;
}

export function desktopKeyNameFromDir(dirName: string): string | null {
  const match = DIR_PATTERN.exec(dirName);
  return match ? `${CACHE_KEY_PREFIX}${match[1]}` : null;
}

export async function transcriptFileName(provider: string, sessionId: string): Promise<string> {
  return `t-${await hashToken(`transcript|${provider}\u0000${sessionId}`)}.enc`;
}

export function generateCacheKey(): string {
  const raw = new Uint8Array(KEY_BYTES);
  globalThis.crypto.getRandomValues(raw);
  return toBase64Url(raw);
}

export function isValidCacheKey(value: unknown): value is string {
  if (typeof value !== "string" || !value) return false;
  try {
    return fromBase64Url(value).byteLength === KEY_BYTES;
  } catch {
    return false;
  }
}

function toArrayBufferView(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(new ArrayBuffer(bytes.byteLength));
  out.set(bytes);
  return out;
}

async function importKey(keyBase64Url: string, usage: KeyUsage[]): Promise<CryptoKey> {
  const subtle = subtleApi();
  if (!subtle) throw new Error("WebCrypto subtle API is not available");
  const raw = fromBase64Url(keyBase64Url);
  if (raw.byteLength !== KEY_BYTES) throw new Error("invalid cache key length");
  return subtle.importKey("raw", toArrayBufferView(raw), { name: "AES-GCM" }, false, usage);
}

export function cacheAad(desktopId: string, slot: string): string {
  return `fuyu-cache/v1|${desktopId}|${slot}`;
}

export async function sealCachePayload(keyBase64Url: string, aad: string, value: unknown): Promise<string> {
  const subtle = subtleApi();
  if (!subtle) throw new Error("WebCrypto subtle API is not available");
  const key = await importKey(keyBase64Url, ["encrypt"]);
  const iv = new Uint8Array(new ArrayBuffer(IV_BYTES));
  globalThis.crypto.getRandomValues(iv);
  const plain = utf8Bytes(JSON.stringify(value));
  const sealed = new Uint8Array(
    await subtle.encrypt({ name: "AES-GCM", iv, additionalData: utf8Bytes(aad), tagLength: 128 }, key, plain),
  );
  return JSON.stringify({
    v: CACHE_ENVELOPE_VERSION,
    alg: CACHE_ALG,
    iv: toBase64Url(iv),
    ct: toBase64Url(sealed),
  });
}

export async function openCachePayload<T>(keyBase64Url: string, aad: string, rawText: string): Promise<T | null> {
  const subtle = subtleApi();
  if (!subtle || typeof rawText !== "string" || !rawText) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
  const env = parsed as Record<string, unknown>;
  if (env.v !== CACHE_ENVELOPE_VERSION || env.alg !== CACHE_ALG || typeof env.iv !== "string" || typeof env.ct !== "string") {
    return null;
  }
  try {
    const iv = toArrayBufferView(fromBase64Url(env.iv));
    const ct = toArrayBufferView(fromBase64Url(env.ct));
    if (iv.byteLength !== IV_BYTES || ct.byteLength < 16) return null;
    const key = await importKey(keyBase64Url, ["decrypt"]);
    const plain = await subtle.decrypt({ name: "AES-GCM", iv, additionalData: utf8Bytes(aad), tagLength: 128 }, key, ct);
    return JSON.parse(decoder.decode(new Uint8Array(plain))) as T;
  } catch {
    return null;
  }
}
