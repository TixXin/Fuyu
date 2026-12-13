import * as SecureStore from "expo-secure-store";
import { Platform } from "react-native";
import { keychainStore } from "./keychain.ts";
import { fuyuPush } from "./pushNative.ts";

const web = Platform.OS === "web";
const shared = fuyuPush?.keychainSharedGroup;
const own = fuyuPush?.keychainOwnGroup;
const store = keychainStore(SecureStore, SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY, shared && own ? { shared, own } : null);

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

export function readJsonNow<T>(key: string): T | null {
  try {
    return parse<T>(web ? globalThis.localStorage?.getItem(key) ?? null : store.readNow(key));
  } catch {
    return null;
  }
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
