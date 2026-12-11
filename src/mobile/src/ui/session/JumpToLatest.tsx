import { Pressable, StyleSheet, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

export function JumpToLatest({ fresh, onPress }: { fresh: boolean; onPress: () => void }) {
  const palette = useTheme();
  const t = useText();
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={t("sessionJumpLatest")} onPress={onPress} style={[styles.button, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Icon name="down" size={20} color={palette.text} />
      {fresh ? <View style={[styles.dot, { backgroundColor: palette.run, borderColor: palette.surface }]} /> : null}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: { position: "absolute", right: 16, bottom: 12, width: 42, height: 42, borderRadius: 21, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center", shadowColor: "#000000", shadowOpacity: 0.12, shadowRadius: 8, shadowOffset: { width: 0, height: 2 }, elevation: 3 },
  dot: { position: "absolute", top: 2, right: 2, width: 11, height: 11, borderRadius: 6, borderWidth: 2 },
});
