import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_TITLE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useLayoutMetrics } from "../layout.ts";
import { PulseDot } from "../PulseDot.tsx";

function TopIcon({ name, label, palette, onPress }: { name: IconName; label: string; palette: Palette; onPress: () => void }) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [styles.topIcon, pressed && styles.pressed]}
    >
      <Icon name={name} size={23} color={palette.text} />
    </Pressable>
  );
}

export function HomeTopbar({
  palette,
  onScan,
  onSettings,
  onNewSession,
}: {
  palette: Palette;
  onScan: () => void;
  onSettings?: () => void;
  onNewSession?: () => void;
}) {
  const t = useText();
  return (
    <View style={styles.topbar}>
      <View style={styles.brand}>
        <Jellyfish mood="idle" height={26} light={palette.scheme === "light"} />
        <Text maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.brandText, { color: palette.text }]}>
          {t("appName")}
        </Text>
      </View>
      <View style={styles.actions}>
        {onNewSession ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("newSessionEntryA11y")}
            onPress={() => {
              hapticTap();
              onNewSession();
            }}
            style={({ pressed }) => [
              styles.newButton,
              { backgroundColor: palette.surface, borderColor: palette.border },
              pressed && styles.pressed,
            ]}
          >
            <Icon name="plus" size={16} color={palette.accent} />
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.newButtonText, { color: palette.accent }]}>
              {t("newSessionEntry")}
            </Text>
          </Pressable>
        ) : null}
        <TopIcon name="scan" label={t("homeScan")} palette={palette} onPress={onScan} />
        {onSettings ? <TopIcon name="gear" label={t("tabSettings")} palette={palette} onPress={onSettings} /> : null}
      </View>
    </View>
  );
}

export function StatusRow({ palette, label, tone, meta, onPress, hint }: { palette: Palette; label: string; tone: "ok" | "muted" | "warn"; meta: string; onPress?: () => void; hint?: string }) {
  const layout = useLayoutMetrics();
  const color = tone === "ok" ? palette.success : tone === "warn" ? palette.wait : palette.textMuted;
  const pill = (
    <View style={[styles.status, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <PulseDot color={tone === "muted" ? palette.subtle : color} size={6} active={tone === "ok"} />
      <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.statusText, { color }]}>
        {label}
      </Text>
      {onPress ? <Icon name="right" size={12} color={palette.subtle} /> : null}
    </View>
  );
  return (
    <View style={[styles.meta, layout.narrow ? styles.metaNarrow : null]}>
      {onPress ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={hint ? `${label}，${hint}` : label}
          onPress={onPress}
          style={({ pressed }) => [styles.statusHit, pressed && styles.pressed]}
        >
          {pill}
        </Pressable>
      ) : (
        <View style={styles.statusHit}>{pill}</View>
      )}
      <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.code, { color: palette.subtle }]}>
        {meta}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  topbar: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 14, paddingTop: 4, paddingBottom: 2 },
  brand: { flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 6 },
  brandText: { fontSize: 22, fontWeight: "800", letterSpacing: -0.4 },
  actions: { flexDirection: "row", alignItems: "center", gap: 4 },
  newButton: { flexDirection: "row", alignItems: "center", gap: 4, minHeight: 44, paddingHorizontal: 12, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  newButtonText: { fontSize: 13, fontWeight: "700" },
  topIcon: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
  meta: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 8, paddingHorizontal: 24, paddingTop: 2 },
  metaNarrow: { paddingHorizontal: 16 },
  statusHit: { minHeight: 44, justifyContent: "center", flexShrink: 1 },
  pressed: { opacity: 0.72 },
  status: { flexDirection: "row", alignItems: "center", gap: 7, minHeight: 28, paddingVertical: 4, paddingHorizontal: 11, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  statusText: { fontSize: 12, fontWeight: "700", letterSpacing: 0.1, flexShrink: 1 },
  dot: { width: 6, height: 6, borderRadius: 3, flexShrink: 0 },
  code: { fontSize: 12, fontWeight: "600", fontVariant: ["tabular-nums"], flexShrink: 0 },
});
