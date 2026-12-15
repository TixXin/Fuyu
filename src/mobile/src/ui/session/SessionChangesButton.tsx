import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_BADGE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

type Props = {
  count: number;
  added: number;
  removed: number;
  onPress: () => void;
};

export function SessionChangesButton({ count, added, removed, onPress }: Props) {
  const palette = useTheme();
  const t = useText();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t("sessionChangesButtonA11y", { count, added, removed })}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [styles.hit, pressed && styles.pressed]}
    >
      <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Icon name="diff" size={12} color={palette.text} />
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_BADGE} style={[styles.text, { color: palette.text }]}>
          {t("sessionChangesButton", { count })}
        </Text>
      </View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  hit: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pill: {
    flexDirection: "row",
    alignItems: "center",
    gap: 4,
    borderRadius: 14,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 8,
    paddingVertical: 5,
    maxWidth: 110,
  },
  text: { fontSize: 12, fontWeight: "700", fontVariant: ["tabular-nums"] },
  pressed: { opacity: 0.7 },
});
