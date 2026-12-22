import Constants from "expo-constants";
import { Platform } from "react-native";
import { createIdentity, loadIdentity, randomBytes, toBase64Url, type Identity, type StoredIdentity } from "./client.ts";
import { readJson, writeJson } from "./storage.ts";
import { loadWebIdentity } from "./webIdentity.ts";
import { indexedDbVault, localStorageLegacy } from "./webKeyVault.ts";

const IDENTITY_KEY = "fuyu.identity.v1";
const DEVICE_KEY = "fuyu.device.v1";

export type DeviceProfile = { id: string; name: string };

function defaultName(): string {
  const named = Constants.deviceName?.trim();
  if (named) return named.slice(0, 64);
  return Platform.OS === "ios" ? "iPhone" : Platform.OS === "android" ? "Android" : "Browser";
}

let webIdentity: Promise<Identity> | null = null;

export async function ensureIdentity(): Promise<Identity> {
  if (Platform.OS === "web") {
    webIdentity ??= loadWebIdentity(indexedDbVault(), localStorageLegacy(IDENTITY_KEY)).catch((error: unknown) => {
      webIdentity = null;
      throw error;
    });
    return webIdentity;
  }
  const stored = await readJson<StoredIdentity>(IDENTITY_KEY);
  if (stored?.publicKey && stored.privateJwk) {
    try {
      return await loadIdentity(stored);
    } catch {
      return createAndSave();
    }
  }
  return createAndSave();
}

async function createAndSave(): Promise<Identity> {
  const identity = await createIdentity();
  await writeJson(IDENTITY_KEY, { publicKey: identity.publicKey, privateJwk: identity.privateJwk });
  return identity;
}

export async function ensureDevice(): Promise<DeviceProfile> {
  const stored = await readJson<DeviceProfile>(DEVICE_KEY);
  if (stored?.id && stored.name) return stored;
  const profile = { id: `m-${toBase64Url(randomBytes(12))}`, name: defaultName() };
  await writeJson(DEVICE_KEY, profile);
  return profile;
}

export async function renameDevice(name: string): Promise<DeviceProfile> {
  const profile = { ...(await ensureDevice()), name: name.trim().slice(0, 64) || defaultName() };
  await writeJson(DEVICE_KEY, profile);
  return profile;
}
