import { getLocales } from "expo-localization";
import * as Notifications from "expo-notifications";
import { Linking, Platform } from "react-native";
import { language } from "../i18n/language.ts";
import { resolveLang } from "../i18n/format.ts";
import type { PushSystem, Permission } from "./systemTypes.ts";

function permissionOf(state: Notifications.NotificationPermissionsStatus): Permission {
  if (state.granted) return "granted";
  return state.canAskAgain ? "undetermined" : "denied";
}

export function installForegroundHandler(): void {
  Notifications.setNotificationHandler({
    handleNotification: async () => ({ shouldShowBanner: false, shouldShowList: false, shouldPlaySound: false, shouldSetBadge: false }),
  });
}

function create(): PushSystem {
  return {
    platform: Platform.OS === "ios" ? "apns" : "fcm",
    environment: __DEV__ ? "sandbox" : "production",
    language: () => resolveLang(language.get(), getLocales().map((locale) => locale.languageTag)),
    permission: async () => permissionOf(await Notifications.getPermissionsAsync()),
    request: async () => permissionOf(await Notifications.requestPermissionsAsync({ ios: { allowAlert: true, allowBadge: true, allowSound: true } })),
    async token() {
      try {
        const token = await Notifications.getDevicePushTokenAsync();
        return typeof token.data === "string" && token.data ? token.data : null;
      } catch {
        return null;
      }
    },
    onToken(listener) {
      const subscription = Notifications.addPushTokenListener((token) => {
        if (typeof token.data === "string" && token.data) listener(token.data);
      });
      return () => subscription.remove();
    },
    async presented() {
      const list = await Notifications.getPresentedNotificationsAsync();
      return list.map((item) => ({ id: item.request.identifier, data: item.request.content.data }));
    },
    async dismiss(ids) {
      await Promise.all(ids.map((id) => Notifications.dismissNotificationAsync(id).catch(() => undefined)));
    },
    dismissAll: () => Notifications.dismissAllNotificationsAsync(),
    async setBadge(count) {
      await Notifications.setBadgeCountAsync(count).catch(() => false);
    },
    async showLocal(notice) {
      await Notifications.scheduleNotificationAsync({
        content: { title: notice.title, body: notice.body, data: notice.data, sound: true },
        trigger: Platform.OS === "android" ? { channelId: "fuyu.approval" } : null,
      });
    },
    openSettings: () => Linking.openSettings(),
  };
}

export const nativeSystem: PushSystem | null = create();
