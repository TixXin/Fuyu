import { Pressable, StyleSheet, Text } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";

export function StopButton({ palette, onPress }: { palette: Palette; onPress: () => void }) {
  const t = useText();
  const insets = useSafeAreaInsets();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t("dvStop")}
      onPress={onPress}
      style={({ pressed }) => [styles.stop, { bottom: Math.max(insets.bottom, 12) + 8, backgroundColor: palette.danger, opacity: pressed ? 0.85 : 1 }]}
    >
      <Icon name="stop" size={20} color="#ffffff" />
      <Text style={styles.text}>{t("dvStop")}</Text>
    </Pressable>
  );
}

export const STOP_SPACE = 96;

const styles = StyleSheet.create({
  stop: { position: "absolute", left: 16, right: 16, height: 52, borderRadius: 26, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8 },
  text: { color: "#ffffff", fontSize: 17, fontWeight: "800" },
});
