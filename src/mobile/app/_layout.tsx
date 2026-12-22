import "../src/platform/polyfills";
import { Stack } from "expo-router";
import { StatusBar } from "expo-status-bar";
import { useEffect } from "react";
import { AppState } from "react-native";
import { SafeAreaProvider } from "react-native-safe-area-context";
import { biometricApproval } from "../src/core/biometricAuth.ts";
import { connection } from "../src/core/connection.ts";
import { startLocalCache } from "../src/core/localCache.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { watchNetwork } from "../src/core/network.ts";
import { clearShelfCache } from "../src/core/phoneFiles.ts";
import { quickRepliesStore } from "../src/core/quickRepliesStore.ts";
import { startSendQueue } from "../src/core/sendQueue.ts";
import { startShelfCleanup } from "../src/core/shelfCleanup.ts";
import { pushController } from "../src/push/index.ts";
import { liveActivityManager } from "../src/push/liveActivity.ts";
import { registerKeepAliveTask } from "../src/push/keepAlive.ts";
import { installForegroundHandler } from "../src/push/system";
import { useNotificationTaps } from "../src/push/useNotificationTaps";
import { useTheme } from "../src/theme/useTheme.ts";
import { DemoShell } from "../src/ui/home/DemoBanner.tsx";
import { RootErrorBoundary } from "../src/ui/RootErrorBoundary.tsx";
import { useDesktopJellySync } from "../src/ui/jelly/useDesktopJellySync.ts";
import { PermissionPrompt } from "../src/ui/notifications/PermissionPrompt.tsx";
import { PrivacyCover } from "../src/ui/PrivacyCover.tsx";
import { useStatusAnnouncements } from "../src/ui/useStatusAnnouncements.ts";

installForegroundHandler();
registerKeepAliveTask();

export default function RootLayout() {
  const palette = useTheme();
  const demo = useConnection().demo;
  useDesktopJellySync();
  useNotificationTaps();
  useStatusAnnouncements();
  useEffect(() => {
    void connection.load().then(() => {
      liveActivityManager.start();
      return pushController.start();
    }).catch(() => undefined);
    startLocalCache();
    startSendQueue();
    void quickRepliesStore.load();
    const stopShelfCleanup = startShelfCleanup({ clear: clearShelfCache, onForget: (listener) => connection.onForget(listener), pairedCount: () => connection.snapshot().computers.length });
    const subscription = AppState.addEventListener("change", (state) => {
      const active = state === "active";
      if (!active) biometricApproval.invalidate();
      connection.setActive(active);
    });
    const stopNetwork = watchNetwork((network) => connection.setNetwork(network));
    return () => {
      subscription.remove();
      stopNetwork();
      stopShelfCleanup();
    };
  }, []);
  return (
    <SafeAreaProvider>
      <StatusBar style="auto" />
      <DemoShell>
        <RootErrorBoundary>
          <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: palette.background } }}>
            <Stack.Screen name="(tabs)" />
            <Stack.Screen name="new-session" />
            <Stack.Screen name="session" />
            <Stack.Screen name="session-edits" />
            <Stack.Screen name="session-edit-file" />
            <Stack.Screen name="todos" />
            <Stack.Screen name="computers" />
            <Stack.Screen name="plugin-card" />
            <Stack.Screen name="files" />
            <Stack.Screen name="desktop" />
            <Stack.Screen name="grants" />
            <Stack.Screen name="audit" />
            <Stack.Screen name="diagnostics" />
            <Stack.Screen name="self-host" />
            <Stack.Screen name="notifications" />
            <Stack.Screen name="quick-replies" />
            <Stack.Screen name="push" />
            <Stack.Screen name="scan" options={{ presentation: "fullScreenModal", statusBarStyle: "light", statusBarAnimation: "fade", contentStyle: { backgroundColor: "#000000" } }} />
          </Stack>
        </RootErrorBoundary>
      </DemoShell>
      {demo ? null : <PermissionPrompt />}
      <PrivacyCover />
    </SafeAreaProvider>
  );
}
