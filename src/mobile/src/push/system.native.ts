import { getLocales } from "expo-localization";
import { Linking, Platform } from "react-native";
import { language } from "../i18n/language.ts";
import { resolveLang } from "../i18n/format.ts";
import { decideForegroundPresentation, getActiveViewing } from "./foregroundPolicy.ts";
import type { Permission, PushSystem } from "./systemTypes.ts";

type Notifications = typeof import("expo-notifications");

function load(): Notifications | null {
  try {
    return require("expo-notifications") as Notifications;
  } catch {
    return null;
  }
}

const TOKEN_WAIT_MS = 10_000;

function permissionOf(state: { granted?: boolean; canAskAgain?: boolean } | null | undefined): Permission {
  if (state?.granted) return "granted";
  return state?.canAskAgain === false ? "denied" : "undetermined";
}

export function installForegroundHandler(): void {
  try {
    load()?.setNotificationHandler({
      handleNotification: async (notification) =>
        decideForegroundPresentation(notification?.request?.content?.data, getActiveViewing()),
    });
  } catch {
    return;
  }
}

function create(Notifications: Notifications): PushSystem {
  return {
    platform: Platform.OS === "ios" ? "apns" : "fcm",
    environment: __DEV__ ? "sandbox" : "production",
    language: () => resolveLang(language.get(), getLocales().map((locale) => locale.languageTag)),
    permission: () => Notifications.getPermissionsAsync().then(permissionOf, () => "undetermined" as const),
    request: () => Notifications.requestPermissionsAsync({ ios: { allowAlert: true, allowBadge: true, allowSound: true } }).then(permissionOf, () => "denied" as const),
    async token() {
      try {
        const token = await Promise.race([Notifications.getDevicePushTokenAsync(), new Promise<null>((resolve) => setTimeout(() => resolve(null), TOKEN_WAIT_MS))]);
        return typeof token?.data === "string" && token.data ? token.data : null;
      } catch {
        return null;
      }
    },
    onToken(listener) {
      try {
        const subscription = Notifications.addPushTokenListener((token) => {
          if (typeof token?.data === "string" && token.data) listener(token.data);
        });
        return () => subscription.remove();
      } catch {
        return () => undefined;
      }
    },
    async presented() {
      const list = await Notifications.getPresentedNotificationsAsync().catch(() => []);
      return list.map((item) => ({ id: item.request.identifier, data: item.request.content.data }));
    },
    async dismiss(ids) {
      await Promise.all(ids.map((id) => Notifications.dismissNotificationAsync(id).catch(() => undefined)));
    },
    async dismissAll() {
      await Notifications.dismissAllNotificationsAsync().catch(() => undefined);
    },
    async setBadge(count) {
      await Notifications.setBadgeCountAsync(count).catch(() => false);
    },
    async showLocal(notice) {
      await Notifications.scheduleNotificationAsync({
        content: { title: notice.title, body: notice.body, data: notice.data, sound: true },
        trigger: Platform.OS === "android" ? { channelId: "fuyu.approval" } : null,
      }).catch(() => undefined);
    },
    openSettings: () => Linking.openSettings().catch(() => undefined),
  };
}

const loaded = load();
export const nativeSystem: PushSystem | null = loaded ? create(loaded) : null;
