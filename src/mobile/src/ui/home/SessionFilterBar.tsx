import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticSelect } from "../haptics.ts";
import { animateLayout } from "../motion.ts";
import { PulseDot } from "../PulseDot.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import type { SessionFilter, SessionFilterCounts } from "./sessionFilters.ts";

type Props = {
  palette: Palette;
  value: SessionFilter;
  counts: SessionFilterCounts;
  onChange: (next: SessionFilter) => void;
};

export function SessionFilterBar({ palette, value, counts, onChange }: Props) {
  const t = useText();
  const reduced = useReducedMotion();

  const items: { id: SessionFilter; label: string; count: number; dot?: string; pulse?: boolean }[] = [
    { id: "all", label: t("sessionsFilterAll"), count: counts.all },
    ...(counts.needs > 0 || value === "needs"
      ? [{ id: "needs" as const, label: t("sessionsFilterNeeds"), count: counts.needs, dot: palette.wait }]
      : []),
    ...(counts.running > 0 || value === "running"
      ? [{ id: "running" as const, label: t("sessionsFilterRunning"), count: counts.running, dot: palette.run, pulse: true }]
      : []),
  ];

  const pick = (next: SessionFilter) => {
    if (next === value) return;
    hapticSelect();
    animateLayout(reduced);
    onChange(next);
  };

  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.row} style={styles.wrap}>
      {items.map((item) => {
        const selected = item.id === value;
        return (
          <Pressable
            key={item.id}
            accessibilityRole="tab"
            accessibilityLabel={`${item.label} ${item.count}`}
            accessibilityState={{ selected }}
            onPress={() => pick(item.id)}
            style={({ pressed }) => [
              styles.chip,
              {
                backgroundColor: selected ? palette.ink : pressed ? palette.fill : palette.surface,
                borderColor: selected ? palette.ink : palette.border,
              },
            ]}
          >
            {item.dot ? (
              <PulseDot color={selected ? palette.onInk : item.dot} size={6} active={Boolean(item.pulse && !selected)} />
            ) : null}
            <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.label, { color: selected ? palette.onInk : palette.text }]}>
              {item.label}
            </Text>
            <View style={[styles.countBadge, { backgroundColor: selected ? "rgba(128,128,128,0.28)" : palette.fill }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.countText, { color: selected ? palette.onInk : palette.textMuted }]}>
                {item.count}
              </Text>
            </View>
          </Pressable>
        );
      })}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  wrap: { flexGrow: 0, marginTop: 10 },
  row: { gap: 8, alignItems: "center", paddingVertical: 2 },
  chip: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 44, paddingLeft: 14, paddingRight: 10, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  label: { fontSize: 13.5, fontWeight: "600" },
  countBadge: { minWidth: 22, height: 20, borderRadius: 10, paddingHorizontal: 6, alignItems: "center", justifyContent: "center" },
  countText: { fontSize: 11.5, fontWeight: "700", fontVariant: ["tabular-nums"] },
});
