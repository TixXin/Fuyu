import { exportPublicKey, fromBase64Url, type Identity, type StoredIdentity } from "./client.ts";

export type VaultRecord = { publicKey: string; privateKey: CryptoKey };

export type KeyVault = {
  get(): Promise<unknown>;
  add(record: VaultRecord): Promise<void>;
};

export type WebKeyProblem = "WEB_KEY_UNREADABLE" | "WEB_KEY_NOT_KEPT";

export class WebKeyError extends Error {
  readonly code: WebKeyProblem;

  constructor(code: WebKeyProblem, cause?: unknown) {
    super(code, { cause });
    this.code = code;
  }
}

export type LegacyIdentity = {
  read(): StoredIdentity | null;
  remove(): void;
};

const CURVE = { name: "ECDH", namedCurve: "P-256" } as const;

function subtle(): SubtleCrypto {
  const api = globalThis.crypto?.subtle;
  if (!api) throw new Error("WebCrypto subtle API is not available");
  return api;
}

function usable(value: unknown): value is VaultRecord {
  const record = value as VaultRecord | null;
  return Boolean(record && typeof record.publicKey === "string" && record.privateKey && typeof record.privateKey === "object" && record.privateKey.extractable === false);
}

async function readVault(vault: KeyVault): Promise<VaultRecord | null> {
  let value: unknown;
  try {
    value = await vault.get();
  } catch (error) {
    throw error instanceof WebKeyError ? error : new WebKeyError("WEB_KEY_UNREADABLE", error);
  }
  if (value === null || value === undefined) return null;
  if (!usable(value)) throw new WebKeyError("WEB_KEY_UNREADABLE");
  return value;
}

async function publicKeyOf(text: string): Promise<CryptoKey> {
  return subtle().importKey("raw", new Uint8Array(fromBase64Url(text)), CURVE, true, []);
}

async function identityOf(record: VaultRecord): Promise<Identity> {
  try {
    const publicKey = await publicKeyOf(record.publicKey);
    await subtle().deriveBits({ name: CURVE.name, public: publicKey }, record.privateKey, 256);
    return { publicKey: record.publicKey, keys: { privateKey: record.privateKey, publicKey } };
  } catch (error) {
    throw new WebKeyError("WEB_KEY_UNREADABLE", error);
  }
}

async function generate(): Promise<VaultRecord> {
  const pair = await subtle().generateKey(CURVE, false, ["deriveBits"]);
  return { publicKey: await exportPublicKey(pair.publicKey), privateKey: pair.privateKey };
}

async function fromLegacy(stored: StoredIdentity): Promise<VaultRecord> {
  const { d, x, y, kty, crv } = stored.privateJwk;
  const privateKey = await subtle().importKey("jwk", { d, x, y, kty, crv }, CURVE, false, ["deriveBits"]);
  return { publicKey: stored.publicKey, privateKey };
}

async function keep(vault: KeyVault, record: VaultRecord): Promise<VaultRecord> {
  let failure: unknown;
  try {
    await vault.add(record);
  } catch (error) {
    failure = error;
  }
  const kept = await readVault(vault);
  if (!kept) throw new WebKeyError("WEB_KEY_NOT_KEPT", failure);
  return kept;
}

async function importLegacy(legacy: LegacyIdentity): Promise<VaultRecord | null> {
  const old = legacy.read();
  if (!old?.publicKey || !old.privateJwk) return null;
  try {
    return await fromLegacy(old);
  } catch {
    return null;
  }
}

export async function loadWebIdentity(vault: KeyVault, legacy: LegacyIdentity): Promise<Identity> {
  const old = await importLegacy(legacy);
  try {
    const record = (await readVault(vault)) ?? (await keep(vault, old ?? (await generate())));
    const identity = await identityOf(record);
    legacy.remove();
    return identity;
  } catch (error) {
    if (old) return identityOf(old);
    throw error;
  }
}
