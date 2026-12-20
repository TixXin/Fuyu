import { Alert, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { hapticSelect } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

export function KeepAwakeBadge({ palette }: { palette: Palette }) {
  const t = useText();
  const openInfo = () => {
    hapticSelect();
    Alert.alert(t("pcKeepAwakeDialogTitle"), t("pcKeepAwakeDialogBody"), [{ text: t("pcKeepAwakeDialogOk") }]);
  };

  return (
    <View style={styles.row}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("pcKeepAwakeBadgeA11y")}
        onPress={openInfo}
        style={({ pressed }) => [
          styles.badge,
          { backgroundColor: palette.successSoft, borderColor: palette.border, opacity: pressed ? 0.8 : 1 },
        ]}
      >
        <Icon name="sun" size={14} color={palette.success} />
        <Text style={[styles.label, { color: palette.text }]}>{t("pcKeepAwakeBadge")}</Text>
        <Icon name="info" size={14} color={palette.textMuted} />
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", flexWrap: "wrap", alignItems: "center" },
  badge: {
    flexDirection: "row",
    flexWrap: "wrap",
    alignItems: "center",
    gap: 6,
    minHeight: 44,
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderRadius: 22,
    borderWidth: StyleSheet.hairlineWidth,
    maxWidth: "100%",
  },
  label: { fontSize: 13, fontWeight: "700", flexShrink: 1 },
});
