import * as SecureStore from "expo-secure-store";
import { Platform } from "react-native";
import { keychainStore } from "./keychain.ts";
import { fuyuPush } from "./pushNative.ts";

const web = Platform.OS === "web";
const shared = fuyuPush?.keychainSharedGroup;
const own = fuyuPush?.keychainOwnGroup;
const store = keychainStore(SecureStore, SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY, shared && own ? { shared, own } : null);

export type SyncReadResult<T> = { ok: true; value: T | null } | { ok: false; error: unknown };

function parse<T>(text: string | null): T | null {
  if (!text) return null;
  try {
    return JSON.parse(text) as T;
  } catch {
    return null;
  }
}

export async function readJson<T>(key: string): Promise<T | null> {
  return parse<T>(web ? globalThis.localStorage?.getItem(key) ?? null : await store.read(key));
}

export function readJsonNowResult<T>(key: string): SyncReadResult<T> {
  try {
    const raw = web ? globalThis.localStorage?.getItem(key) ?? null : store.readNow(key);
    if (raw === null || raw === "") return { ok: true, value: null };
    return { ok: true, value: JSON.parse(raw) as T };
  } catch (error) {
    return { ok: false, error };
  }
}

export function readJsonNow<T>(key: string): T | null {
  const result = readJsonNowResult<T>(key);
  return result.ok ? result.value : null;
}

export async function writeJson(key: string, value: unknown): Promise<void> {
  const text = JSON.stringify(value);
  if (web) globalThis.localStorage?.setItem(key, text);
  else await store.write(key, text);
}

export async function removeKey(key: string): Promise<void> {
  if (web) globalThis.localStorage?.removeItem(key);
  else await store.remove(key);
}
