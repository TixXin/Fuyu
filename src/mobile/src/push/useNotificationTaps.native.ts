import * as Notifications from "expo-notifications";
import { router, useRootNavigationState } from "expo-router";
import { useEffect, useRef } from "react";
import { targetFromNotificationData, targetParams } from "./deepLink.ts";

export function useNotificationTaps(): void {
  const ready = Boolean(useRootNavigationState()?.key);
  const last = Notifications.useLastNotificationResponse();
  const handled = useRef(new Set<string>());
  useEffect(() => {
    if (!ready || !last || last.actionIdentifier !== Notifications.DEFAULT_ACTION_IDENTIFIER) return;
    const key = `${last.notification.request.identifier}|${last.notification.date}`;
    if (handled.current.has(key)) return;
    handled.current.add(key);
    const target = targetFromNotificationData(last.notification.request.content.data);
    if (target) router.push({ pathname: "/push", params: targetParams(target) });
  }, [ready, last]);
}
