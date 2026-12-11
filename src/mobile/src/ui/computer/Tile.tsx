import type { ReactNode } from "react";
import { Alert, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon, type IconName } from "../Icon.tsx";

type Props = { icon: IconName; title: string; palette: Palette; off?: boolean; wide?: boolean; onPress?: () => void; children?: ReactNode };

export function useTurnOnHint() {
  const t = useText();
  return (title: string) => Alert.alert(t("pcTurnOnTitle", { name: title }), t("pcTurnOnBody"));
}

export function Tile({ icon, title, palette, off = false, wide = false, onPress, children }: Props) {
  const t = useText();
  const hint = useTurnOnHint();
  const press = off ? () => hint(title) : onPress;
  return (
    <Pressable
      accessibilityRole={press ? "button" : undefined}
      accessibilityLabel={off ? `${title}, ${t("clipTurnOnAtComputer")}` : title}
      disabled={!press}
      onPress={press}
      style={({ pressed }) => [styles.tile, wide ? styles.wide : styles.half, { backgroundColor: pressed ? palette.fill : off ? palette.group : palette.surface, borderColor: palette.border }]}
    >
      <View style={styles.head}>
        <Icon name={icon} size={16} color={off ? palette.subtle : palette.textMuted} />
        <Text numberOfLines={1} style={[styles.name, { color: off ? palette.subtle : palette.textMuted }]}>
          {title}
        </Text>
        {onPress && !off ? <Icon name="right" size={14} color={palette.subtle} /> : null}
      </View>
      {off ? <Text style={[styles.off, { color: palette.subtle }]}>{t("clipTurnOnAtComputer")}</Text> : children}
    </Pressable>
  );
}

export function RoundButton({ icon, label, palette, onPress, ink = false, dim = false }: { icon: IconName; label: string; palette: Palette; onPress: () => void; ink?: boolean; dim?: boolean }) {
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} hitSlop={6} onPress={onPress} style={({ pressed }) => [styles.round, { backgroundColor: ink ? palette.ink : pressed ? palette.fill : palette.group, opacity: dim ? 0.4 : 1 }]}>
      <Icon name={icon} size={16} color={ink ? palette.onInk : palette.text} />
    </Pressable>
  );
}

export function Chip({ label, palette, on = false, dim = false, onPress }: { label: string; palette: Palette; on?: boolean; dim?: boolean; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="button" accessibilityState={{ selected: on }} onPress={onPress} style={[styles.chip, { backgroundColor: on ? palette.ink : palette.group, opacity: dim ? 0.45 : 1 }]}>
      <Text numberOfLines={1} style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>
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
  off: { fontSize: 13 },
  round: { width: 34, height: 34, borderRadius: 17, alignItems: "center", justifyContent: "center" },
  chip: { height: 30, maxWidth: "100%", paddingHorizontal: 12, borderRadius: 15, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 13, fontWeight: "600" },
});
