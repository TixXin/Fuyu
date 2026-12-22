import { registerHooks } from "node:module";

export const secureStore = new Map();
globalThis.__fuyuPhoneStore = secureStore;

const networkListeners = new Set();
let networkState = { type: "WIFI", isConnected: true };
globalThis.__fuyuPhoneNetwork = {
  read: () => networkState,
  listen: (listener) => {
    networkListeners.add(listener);
    return { remove: () => networkListeners.delete(listener) };
  },
};

export const phoneNetwork = {
  set(type) {
    networkState = { type, isConnected: type !== "NONE" };
    for (const listener of networkListeners) listener(networkState);
  },
  get listeners() {
    return networkListeners.size;
  },
};

const STUBS = {
  "expo-secure-store": [
    "const store = globalThis.__fuyuPhoneStore;",
    "export const AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY = 0;",
    "export const getItem = (key) => store.get(key) ?? null;",
    "export const getItemAsync = async (key) => store.get(key) ?? null;",
    "export const setItemAsync = async (key, value) => void store.set(key, value);",
    "export const deleteItemAsync = async (key) => void store.delete(key);",
  ].join("\n"),
  "expo-network": [
    "const net = globalThis.__fuyuPhoneNetwork;",
    "export const getNetworkStateAsync = async () => net.read();",
    "export const addNetworkStateListener = (listener) => net.listen(listener);",
  ].join("\n"),
  expo: "export const requireOptionalNativeModule = () => null;",
  "expo-haptics": "export const ImpactFeedbackStyle = { Light: 0, Medium: 1 }; export const NotificationFeedbackType = { Warning: 0 }; export const impactAsync = async () => undefined; export const selectionAsync = async () => undefined; export const notificationAsync = async () => undefined;",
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
  const [{ Connection }, { resumeLog }, network] = await Promise.all([
    import("../../../src/mobile/src/core/connection.ts"),
    import("../../../src/mobile/src/core/resumeLog.ts"),
    import("../../../src/mobile/src/core/network.ts"),
  ]);
  return { Connection, resumeLog, watchNetwork: network.watchNetwork, networkTypeOf: network.networkTypeOf };
}

export function confirmCodes(phone) {
  return phone.subscribe(() => {
    if (phone.snapshot().codePending) phone.answerCheckCode(true);
  });
}

export async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  for (;;) {
    const value = check();
    if (value) return value;
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

export function waitForBothCodes(phone, computerAsked, timeoutMs = 5000) {
  return waitFor(() => computerAsked() && phone.snapshot().checkCode, timeoutMs);
}
