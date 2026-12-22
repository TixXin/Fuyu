import { useIsFocused } from "expo-router";
import { useLayoutEffect, useState } from "react";
import { Platform } from "react-native";
import { fuyuPush } from "../core/pushNative.ts";
import { createScreenGuard } from "../core/screenGuard.ts";
import { storedChoice } from "../core/storedChoice.ts";
import { useConnection } from "../core/useConnection.ts";

export const screenGuardAvailable = Platform.OS === "android" && Boolean(fuyuPush?.setScreenSecure);
export const screenGuardChoice = storedChoice<"on" | "off">("fuyu.screenGuard.v1", (value) => (value === "off" ? "off" : "on"));

const guard = createScreenGuard(async (on) => {
  await fuyuPush?.setScreenSecure?.(on);
});
if (screenGuardAvailable) {
  guard.setEnabled(screenGuardChoice.get() === "on");
  screenGuardChoice.subscribe(() => guard.setEnabled(screenGuardChoice.get() === "on"));
}

export function useScreenGuard(sensitive = true): boolean {
  const focused = useIsFocused();
  const demo = useConnection().demo;
  const needed = screenGuardAvailable && sensitive && focused && !demo;
  const [ready, setReady] = useState(false);
  useLayoutEffect(() => {
    if (!needed) return undefined;
    let current = true;
    const { ready: applied, release } = guard.hold();
    void applied.then(() => {
      if (current) setReady(true);
    });
    return () => {
      current = false;
      setReady(false);
      release();
    };
  }, [needed]);
  return !needed || ready;
}
