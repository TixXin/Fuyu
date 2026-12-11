import "../src/platform/polyfills";
import { Stack } from "expo-router";
import { StatusBar } from "expo-status-bar";
import { useEffect } from "react";
import { AppState } from "react-native";
import { SafeAreaProvider } from "react-native-safe-area-context";
import { connection } from "../src/core/connection.ts";
import { watchNetwork } from "../src/core/network.ts";
import { startSendQueue } from "../src/core/sendQueue.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { useDesktopJellySync } from "../src/ui/jelly/useDesktopJellySync.ts";

export default function RootLayout() {
  const palette = useTheme();
  useDesktopJellySync();
  useEffect(() => {
    void connection.load();
    startSendQueue();
    const subscription = AppState.addEventListener("change", (state) => connection.setActive(state === "active"));
    const stopNetwork = watchNetwork((network) => connection.setNetwork(network));
    return () => {
      subscription.remove();
      stopNetwork();
    };
  }, []);
  return (
    <SafeAreaProvider>
      <StatusBar style="auto" />
      <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: palette.background } }}>
        <Stack.Screen name="(tabs)" />
        <Stack.Screen name="session" />
        <Stack.Screen name="clipboard" />
        <Stack.Screen name="computer" />
        <Stack.Screen name="computers" />
        <Stack.Screen name="plugin-card" />
        <Stack.Screen name="files" />
        <Stack.Screen name="desktop" />
        <Stack.Screen name="grants" />
        <Stack.Screen name="audit" />
        <Stack.Screen name="diagnostics" />
        <Stack.Screen name="self-host" />
        <Stack.Screen name="scan" options={{ presentation: "fullScreenModal", contentStyle: { backgroundColor: "#000000" } }} />
      </Stack>
    </SafeAreaProvider>
  );
}
