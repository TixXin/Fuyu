import type { ReactNode } from "react";
import { Alert, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { useLayoutMetrics } from "../layout.ts";

type Props = { icon: IconName; title: string; palette: Palette; off?: boolean; wide?: boolean; onPress?: () => void; children?: ReactNode };

export function useTurnOnHint() {
  const t = useText();
  return (title: string) => Alert.alert(t("pcTurnOnTitle", { name: title }), t("pcTurnOnBody"));
}

export function Tile({ icon, title, palette, off = false, wide = false, onPress, children }: Props) {
  const t = useText();
  const hint = useTurnOnHint();
  const layout = useLayoutMetrics();
  const full = wide || layout.singleColumn;
  const press = off ? () => hint(title) : onPress;
  const content = (
    <>
      <View style={styles.head}>
        <Icon name={icon} size={16} color={off ? palette.subtle : palette.textMuted} />
        <Text accessibilityRole={press ? undefined : "header"} numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.name, { color: off ? palette.subtle : palette.textMuted }]}>
          {title}
        </Text>
        {onPress && !off ? <Icon name="right" size={14} color={palette.subtle} /> : null}
      </View>
      {off ? (
        <View style={styles.locked}>
          <View style={styles.lockedHead}>
            <Icon name="lock" size={13} color={palette.wait} />
            <Text style={[styles.lockedTitle, { color: palette.textMuted }]}>{t("pcTileLockedTitle")}</Text>
          </View>
          <Text style={[styles.lockedBody, { color: palette.subtle }]}>{t("pcTileLockedBody")}</Text>
        </View>
      ) : (
        children
      )}
    </>
  );

  if (!press) {
    return <View style={[styles.tile, full ? styles.wide : styles.half, { backgroundColor: palette.surface, borderColor: palette.border }]}>{content}</View>;
  }

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={off ? `${title}，${t("pcTileLockedA11y")}` : title}
      onPress={press}
      style={({ pressed }) => [styles.tile, full ? styles.wide : styles.half, { backgroundColor: pressed ? palette.fill : off ? palette.group : palette.surface, borderColor: palette.border }]}
    >
      {content}
    </Pressable>
  );
}

export function RoundButton({ icon, label, palette, onPress, ink = false, dim = false }: { icon: IconName; label: string; palette: Palette; onPress: () => void; ink?: boolean; dim?: boolean }) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [
        styles.round,
        { backgroundColor: ink ? palette.ink : pressed ? palette.fill : palette.group, opacity: dim ? 0.4 : 1 },
        pressed ? styles.pressed : null,
      ]}
    >
      <Icon name={icon} size={16} color={ink ? palette.onInk : palette.text} />
    </Pressable>
  );
}

export function Chip({ label, a11yLabel, palette, on = false, dim = false, onPress }: { label: string; a11yLabel?: string; palette: Palette; on?: boolean; dim?: boolean; onPress: () => void }) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={a11yLabel ?? label}
      accessibilityState={{ selected: on }}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [
        styles.chip,
        { backgroundColor: on ? palette.ink : pressed ? palette.fill : palette.group, opacity: dim ? 0.45 : 1 },
        pressed ? styles.pressed : null,
      ]}
    >
      <Text numberOfLines={2} style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>
        {label}
      </Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  tile: { borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 8, minHeight: 108 },
  half: { width: "48.5%" },
  wide: { width: "100%" },
  head: { flexDirection: "row", alignItems: "center", gap: 6 },
  name: { flex: 1, fontSize: 13, fontWeight: "700" },
  locked: { gap: 4 },
  lockedHead: { flexDirection: "row", alignItems: "center", gap: 5 },
  lockedTitle: { flex: 1, fontSize: 13, fontWeight: "600" },
  lockedBody: { fontSize: 12, lineHeight: 16 },
  round: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  chip: { minHeight: 44, maxWidth: "100%", paddingHorizontal: 14, paddingVertical: 8, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  pressed: { transform: [{ scale: 0.94 }] },
  chipText: { fontSize: 13, fontWeight: "600", textAlign: "center" },
});
