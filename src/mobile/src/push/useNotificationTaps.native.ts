import { router, useRootNavigationState } from "expo-router";
import { useEffect, useRef } from "react";
import { targetFromNotificationData, targetParams } from "./deepLink.ts";

type Notifications = typeof import("expo-notifications");

function load(): Notifications | null {
  try {
    return require("expo-notifications") as Notifications;
  } catch {
    return null;
  }
}

const Notifications = load();

const useLast = Notifications ? Notifications.useLastNotificationResponse : () => undefined;

export function useNotificationTaps(): void {
  const ready = Boolean(useRootNavigationState()?.key);
  const last = useLast();
  const handled = useRef(new Set<string>());
  useEffect(() => {
    if (!Notifications || !ready || !last || last.actionIdentifier !== Notifications.DEFAULT_ACTION_IDENTIFIER) return;
    const key = `${last.notification.request.identifier}|${last.notification.date}`;
    if (handled.current.has(key)) return;
    handled.current.add(key);
    const target = targetFromNotificationData(last.notification.request.content.data);
    if (target) router.push({ pathname: "/push", params: targetParams(target) });
  }, [ready, last]);
}
