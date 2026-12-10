import { StyleSheet, Text, View } from "react-native";
import { font, space } from "../theme/tokens.ts";
import { useTheme } from "../theme/useTheme.ts";

export function EmptyState({ message }: { message: string }) {
  const palette = useTheme();
  return (
    <View style={styles.wrap}>
      <Text style={[styles.text, { color: palette.textMuted }]}>{message}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { flex: 1, alignItems: "center", justifyContent: "center", padding: space.xl },
  text: { fontSize: font.body, lineHeight: 22, textAlign: "center", maxWidth: 360 },
});
