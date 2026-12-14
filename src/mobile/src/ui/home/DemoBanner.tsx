import { router } from "expo-router";
import { useEffect, type ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { SafeAreaInsetsContext, useSafeAreaInsets } from "react-native-safe-area-context";
import { connection } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { CONTENT_MAX_WIDTH } from "../layout.ts";

export function DemoBanner() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const exit = () => {
    connection.exitDemo();
    router.replace("/");
  };
  return (
    <View style={[styles.wrap, { paddingTop: insets.top, backgroundColor: palette.surface, borderBottomColor: palette.border }]}>
      <View style={styles.bar}>
        <View style={[styles.dot, { backgroundColor: palette.wait }]} />
        <Text numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.text, { color: palette.text }]}>
          {t("demoBannerText")}
        </Text>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("demoExitLabel")}
          onPress={exit}
          style={({ pressed }) => [styles.hit, pressed && styles.pressed]}
        >
          <View style={[styles.pill, { backgroundColor: palette.ink }]}>
            <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.pillText, { color: palette.onInk }]}>
              {t("demoExit")}
            </Text>
          </View>
        </Pressable>
      </View>
    </View>
  );
}

export function DemoShell({ children }: { children: ReactNode }) {
  const snap = useConnection();
  const insets = useSafeAreaInsets();
  const lang = useLang();

  useEffect(() => {
    if (snap.demo) connection.setDemoLang(lang);
  }, [snap.demo, lang]);

  if (!snap.demo) return <>{children}</>;
  const childInsets = { ...insets, top: 0 };
  return (
    <View style={styles.shell}>
      <DemoBanner />
      <SafeAreaInsetsContext.Provider value={childInsets}>
        <View style={styles.shell}>{children}</View>
      </SafeAreaInsetsContext.Provider>
    </View>
  );
}

const styles = StyleSheet.create({
  shell: { flex: 1 },
  wrap: { borderBottomWidth: StyleSheet.hairlineWidth },
  bar: { flexDirection: "row", alignItems: "center", gap: 8, minHeight: 44, paddingLeft: 16, paddingRight: 10, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  dot: { width: 7, height: 7, borderRadius: 4, flexShrink: 0 },
  text: { flex: 1, fontSize: 13, lineHeight: 18, fontWeight: "600" },
  hit: { minHeight: 44, minWidth: 44, alignItems: "center", justifyContent: "center", paddingHorizontal: 4 },
  pressed: { opacity: 0.75 },
  pill: { minHeight: 30, paddingHorizontal: 12, paddingVertical: 5, borderRadius: 15, alignItems: "center", justifyContent: "center" },
  pillText: { fontSize: 12.5, fontWeight: "700" },
});
