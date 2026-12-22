import { exportPublicKey, fromBase64Url, type Identity, type StoredIdentity } from "./client.ts";

export type VaultRecord = { publicKey: string; privateKey: CryptoKey };

export type KeyVault = {
  get(): Promise<VaultRecord | null>;
  put(record: VaultRecord): Promise<void>;
};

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

function usable(record: VaultRecord | null): record is VaultRecord {
  return Boolean(record && typeof record.publicKey === "string" && record.privateKey && typeof record.privateKey === "object" && record.privateKey.extractable === false);
}

async function publicKeyOf(text: string): Promise<CryptoKey> {
  return subtle().importKey("raw", new Uint8Array(fromBase64Url(text)), CURVE, true, []);
}

async function identityOf(record: VaultRecord): Promise<Identity> {
  return { publicKey: record.publicKey, keys: { privateKey: record.privateKey, publicKey: await publicKeyOf(record.publicKey) } };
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

async function stored(vault: KeyVault, record: VaultRecord): Promise<boolean> {
  try {
    await vault.put(record);
    const back = await vault.get();
    return usable(back) && back.publicKey === record.publicKey;
  } catch {
    return false;
  }
}

export async function loadWebIdentity(vault: KeyVault, legacy: LegacyIdentity): Promise<Identity> {
  const saved = await vault.get().catch(() => null);
  if (usable(saved)) {
    legacy.remove();
    return identityOf(saved);
  }
  const old = legacy.read();
  if (old?.publicKey && old.privateJwk) {
    try {
      const record = await fromLegacy(old);
      if (await stored(vault, record)) legacy.remove();
      return identityOf(record);
    } catch {
      legacy.remove();
    }
  }
  const record = await generate();
  await stored(vault, record);
  return identityOf(record);
}
