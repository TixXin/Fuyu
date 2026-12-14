import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { CONTENT_MAX_WIDTH } from "../layout.ts";

export function StopButton({ palette, onPress }: { palette: Palette; onPress: () => void }) {
  const t = useText();
  const insets = useSafeAreaInsets();
  return (
    <View pointerEvents="box-none" style={[styles.wrap, { bottom: Math.max(insets.bottom, 12) + 8 }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("dvStop")}
        onPress={onPress}
        style={({ pressed }) => [styles.stop, { backgroundColor: palette.danger, opacity: pressed ? 0.85 : 1 }]}
      >
        <Icon name="stop" size={20} color="#ffffff" />
        <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={styles.text}>{t("dvStop")}</Text>
      </Pressable>
    </View>
  );
}

export const STOP_SPACE = 104;

const styles = StyleSheet.create({
  wrap: { position: "absolute", left: 16, right: 16, alignItems: "center" },
  stop: { width: "100%", maxWidth: CONTENT_MAX_WIDTH - 32, minHeight: 52, paddingVertical: 12, paddingHorizontal: 18, borderRadius: 26, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8 },
  text: { color: "#ffffff", fontSize: 17, fontWeight: "800", textAlign: "center" },
});
