import { registerHooks } from "node:module";

export const secureStore = new Map();
globalThis.__fuyuPhoneStore = secureStore;

const STUBS = {
  "expo-secure-store": [
    "const store = globalThis.__fuyuPhoneStore;",
    "export const AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY = 0;",
    "export const getItem = (key) => store.get(key) ?? null;",
    "export const getItemAsync = async (key) => store.get(key) ?? null;",
    "export const setItemAsync = async (key, value) => void store.set(key, value);",
    "export const deleteItemAsync = async (key) => void store.delete(key);",
  ].join("\n"),
  "react-native": 'export const Platform = { OS: "ios" };',
  "expo-constants": 'export default { deviceName: "Test phone" };',
};

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (Object.hasOwn(STUBS, specifier)) return { url: `fuyu-phone-stub:${specifier}`, shortCircuit: true };
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url.startsWith("fuyu-phone-stub:")) return { format: "module", source: STUBS[url.slice("fuyu-phone-stub:".length)], shortCircuit: true };
    return nextLoad(url, context);
  },
});

export async function loadPhone() {
  const [{ Connection }, { resumeLog }] = await Promise.all([import("../../../src/mobile/src/core/connection.ts"), import("../../../src/mobile/src/core/resumeLog.ts")]);
  return { Connection, resumeLog };
}
