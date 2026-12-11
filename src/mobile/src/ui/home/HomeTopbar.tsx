import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

function TopIcon({ name, label, palette, onPress }: { name: IconName; label: string; palette: Palette; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} hitSlop={8} onPress={onPress} style={styles.topIcon}>
      <Icon name={name} size={24} color={palette.text} />
    </Pressable>
  );
}

export function HomeTopbar({ palette, onScan, onSettings }: { palette: Palette; onScan: () => void; onSettings: () => void }) {
  const t = useText();
  return (
    <View style={styles.topbar}>
      <View style={styles.brand}>
        <Jellyfish mood="idle" height={26} light={palette.scheme === "light"} />
        <Text style={[styles.brandText, { color: palette.text }]}>{t("appName")}</Text>
      </View>
      <View style={styles.actions}>
        <TopIcon name="scan" label={t("homeScan")} palette={palette} onPress={onScan} />
        <TopIcon name="gear" label={t("tabSettings")} palette={palette} onPress={onSettings} />
      </View>
    </View>
  );
}

export function StatusRow({ palette, label, tone, meta, onPress, hint }: { palette: Palette; label: string; tone: "ok" | "muted" | "warn"; meta: string; onPress?: () => void; hint?: string }) {
  const color = tone === "ok" ? palette.success : tone === "warn" ? palette.wait : palette.textMuted;
  return (
    <View style={styles.meta}>
      <Pressable accessibilityRole={onPress ? "button" : undefined} accessibilityHint={hint} disabled={!onPress} onPress={onPress} style={({ pressed }) => [styles.status, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}>
        <View style={[styles.dot, { backgroundColor: tone === "muted" ? palette.subtle : color }]} />
        <Text style={[styles.statusText, { color }]}>{label}</Text>
        {onPress ? <Icon name="right" size={12} color={palette.subtle} /> : null}
      </Pressable>
      <Text style={[styles.code, { color: palette.subtle }]}>{meta}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  topbar: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 20, paddingTop: 8, paddingBottom: 6 },
  brand: { flexDirection: "row", alignItems: "center", gap: 8 },
  brandText: { fontSize: 22, fontWeight: "800", letterSpacing: -0.4 },
  actions: { flexDirection: "row", alignItems: "center", gap: 14 },
  topIcon: { width: 32, height: 32, alignItems: "center", justifyContent: "center" },
  meta: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 24, paddingTop: 10 },
  status: { flexDirection: "row", alignItems: "center", gap: 7, height: 26, paddingHorizontal: 10, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  statusText: { fontSize: 11.5, fontWeight: "700", letterSpacing: 0.2 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  code: { fontFamily: MONO, fontSize: 11, fontWeight: "600", letterSpacing: 0.6 },
});
