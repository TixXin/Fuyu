import { Pressable, StyleSheet, Text, View } from "react-native";
import { formatUsagePercent, type SessionUsageBadge } from "../../core/agentUsage.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_BADGE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { levelColor } from "./UsageBarRow.tsx";

type Props = {
  agent: string;
  badge: SessionUsageBadge;
  onPress: () => void;
};

export function SessionQuotaBadge({ agent, badge, onPress }: Props) {
  const palette = useTheme();
  const t = useText();
  const percent = formatUsagePercent(badge.window.used);
  const tone = levelColor(badge.level, palette);
  const label = badge.level === "exhausted" ? t("usageHeaderFullChip") : percent;
  const a11y =
    badge.level === "exhausted"
      ? t("usageHeaderFullA11y", { agent })
      : t("usageHeaderLowA11y", { agent, percent });

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={a11y}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [styles.hit, pressed && styles.pressed]}
    >
      <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: tone }]}>
        <Icon name="zap" size={12} color={tone} />
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_BADGE} style={[styles.text, { color: tone }]}>
          {label}
        </Text>
      </View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  hit: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pill: { flexDirection: "row", alignItems: "center", gap: 4, borderRadius: 14, borderWidth: 1, paddingHorizontal: 8, paddingVertical: 4, maxWidth: 96 },
  text: { fontSize: 12, fontWeight: "700", fontVariant: ["tabular-nums"] },
  pressed: { opacity: 0.7 },
});
