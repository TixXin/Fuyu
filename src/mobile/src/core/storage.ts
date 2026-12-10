import * as SecureStore from "expo-secure-store";
import { Platform } from "react-native";

const web = Platform.OS === "web";

function parse<T>(text: string | null): T | null {
  if (!text) return null;
  try {
    return JSON.parse(text) as T;
  } catch {
    return null;
  }
}

export async function readJson<T>(key: string): Promise<T | null> {
  return parse<T>(web ? globalThis.localStorage?.getItem(key) ?? null : await SecureStore.getItemAsync(key));
}

export function readJsonNow<T>(key: string): T | null {
  try {
    return parse<T>(web ? globalThis.localStorage?.getItem(key) ?? null : SecureStore.getItem(key));
  } catch {
    return null;
  }
}

export async function writeJson(key: string, value: unknown): Promise<void> {
  const text = JSON.stringify(value);
  if (web) globalThis.localStorage?.setItem(key, text);
  else await SecureStore.setItemAsync(key, text, { keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY });
}

export async function removeKey(key: string): Promise<void> {
  if (web) globalThis.localStorage?.removeItem(key);
  else await SecureStore.deleteItemAsync(key);
}
