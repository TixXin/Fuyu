import { useEffect, useState } from "react";
import { AppState, Platform, StyleSheet, Text, View } from "react-native";
import { biometricApproval } from "../core/biometricAuth.ts";
import { useText } from "../i18n/useText.ts";
import { useTheme } from "../theme/useTheme.ts";
import { shouldCoverApp } from "./privacyCover.ts";

export function PrivacyCover() {
  const palette = useTheme();
  const t = useText();
  const [covered, setCovered] = useState(false);
  useEffect(() => {
    const subscription = AppState.addEventListener("change", (state) => setCovered(shouldCoverApp(Platform.OS, state, biometricApproval.isPrompting())));
    return () => subscription.remove();
  }, []);
  if (!covered) return null;
  return (
    <View pointerEvents="none" importantForAccessibility="no-hide-descendants" accessibilityElementsHidden style={[StyleSheet.absoluteFill, styles.cover, { backgroundColor: palette.background }]}>
      <Text style={[styles.name, { color: palette.textMuted }]}>{t("appName")}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  cover: { alignItems: "center", justifyContent: "center", zIndex: 1000 },
  name: { fontSize: 22, fontWeight: "700" },
});
