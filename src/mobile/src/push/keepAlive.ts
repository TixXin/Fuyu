import { AppRegistry, Platform } from "react-native";
import { fuyuPush } from "../core/pushNative.ts";
import type { KeepAliveNative } from "./controller.ts";

function create(): KeepAliveNative | null {
  const native = fuyuPush;
  if (Platform.OS !== "android" || !native?.startKeepAlive || !native.stopKeepAlive || !native.keepAliveRunning) return null;
  const safe = (run: () => void) => {
    try {
      run();
    } catch {
      return;
    }
  };
  return {
    start: () => safe(() => native.startKeepAlive?.()),
    stop: () => safe(() => native.stopKeepAlive?.()),
    running: () => {
      try {
        return Boolean(native.keepAliveRunning?.());
      } catch {
        return false;
      }
    },
  };
}

export const nativeKeepAlive: KeepAliveNative | null = create();

export function registerKeepAliveTask(): void {
  if (!nativeKeepAlive) return;
  try {
    AppRegistry.registerHeadlessTask("FuyuKeepAlive", () => async () => new Promise<void>(() => undefined));
  } catch {
    return;
  }
}
