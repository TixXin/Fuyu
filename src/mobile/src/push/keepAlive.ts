import { AppRegistry, Platform } from "react-native";
import { fuyuPush } from "../core/pushNative.ts";
import type { KeepAliveNative } from "./controller.ts";

function create(): KeepAliveNative | null {
  const native = fuyuPush;
  if (Platform.OS !== "android" || !native?.startKeepAlive || !native.stopKeepAlive || !native.keepAliveRunning) return null;
  return { start: () => native.startKeepAlive?.(), stop: () => native.stopKeepAlive?.(), running: () => Boolean(native.keepAliveRunning?.()) };
}

export const nativeKeepAlive: KeepAliveNative | null = create();

export function registerKeepAliveTask(): void {
  if (!nativeKeepAlive) return;
  AppRegistry.registerHeadlessTask("FuyuKeepAlive", () => async () => new Promise<void>(() => undefined));
}
