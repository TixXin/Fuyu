import { useEffect, useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";

const DELAY_MS = 1200;

export function ConnectionBanner({ state, desktopId }: { state: string; desktopId?: string | null }) {
  const palette = useTheme();
  const t = useText();
  const down = state !== "online";
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!down) {
      setShown(false);
      return undefined;
    }
    const timer = setTimeout(() => setShown(true), DELAY_MS);
    return () => clearTimeout(timer);
  }, [down]);
  if (!down || !shown) return null;
  const connecting = state === "connecting";
  return (
    <View accessibilityLiveRegion="polite" style={[styles.banner, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.dot, { backgroundColor: connecting ? palette.wait : palette.danger }]} />
      <Text numberOfLines={1} style={[styles.text, { color: palette.text }]}>
        {connecting ? t("sessionReconnecting") : t("sessionOffline")}
      </Text>
      {connecting ? null : (
        <Pressable accessibilityRole="button" accessibilityLabel={t("pairedRetry")} onPress={() => void connection.reconnect(desktopId ?? undefined)} style={[styles.retry, { backgroundColor: palette.ink }]}>
          <Text style={[styles.retryText, { color: palette.onInk }]}>{t("pairedRetry")}</Text>
        </Pressable>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  banner: { position: "absolute", top: 8, left: 12, right: 12, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 14, paddingRight: 6, paddingVertical: 4, minHeight: 52, borderRadius: 26, borderWidth: StyleSheet.hairlineWidth },
  dot: { width: 8, height: 8, borderRadius: 4 },
  text: { flex: 1, fontSize: 13.5, fontWeight: "600" },
  retry: { minHeight: 44, paddingHorizontal: 14, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  retryText: { fontSize: 13, fontWeight: "700" },
});
