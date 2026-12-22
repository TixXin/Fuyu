import { useIsFocused } from "expo-router";
import { useEffect, useEffectEvent, useLayoutEffect, useSyncExternalStore } from "react";
import { Alert, Platform } from "react-native";
import { fuyuPush } from "../core/pushNative.ts";
import { createScreenGuard } from "../core/screenGuard.ts";
import { storedChoice } from "../core/storedChoice.ts";
import { useConnection } from "../core/useConnection.ts";
import { useText } from "../i18n/useText.ts";

export const screenGuardAvailable = Platform.OS === "android" && Boolean(fuyuPush?.setScreenSecure);
export const screenGuardChoice = storedChoice<"on" | "off">("fuyu.screenGuard.v1", (value) => (value === "off" ? "off" : "on"));

const guard = createScreenGuard(async (on) => {
  await fuyuPush?.setScreenSecure?.(on);
});
if (screenGuardAvailable) {
  guard.setEnabled(screenGuardChoice.get() === "on");
  screenGuardChoice.subscribe(() => guard.setEnabled(screenGuardChoice.get() === "on"));
}

export function useScreenGuard(sensitive = true, asked = false, takeBack?: () => void): boolean {
  const t = useText();
  const focused = useIsFocused();
  const demo = useConnection().demo;
  const needed = screenGuardAvailable && sensitive && focused && !demo;
  const state = useSyncExternalStore(guard.subscribe, guard.state, guard.state);
  const blocked = needed && asked && state === "failed";
  useLayoutEffect(() => (needed ? guard.hold().release : undefined), [needed]);
  const refuse = useEffectEvent(() => {
    takeBack?.();
    Alert.alert(t("screenGuardTitle"), t("screenGuardFailed"));
  });
  useEffect(() => {
    if (blocked) refuse();
  }, [blocked]);
  return !needed || state === "ready";
}
