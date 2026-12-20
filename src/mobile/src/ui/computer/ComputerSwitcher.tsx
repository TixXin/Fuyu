import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticSelect } from "../haptics.ts";
import { PulseDot } from "../PulseDot.tsx";

export function ComputerSwitcher() {
  const palette = useTheme();
  const t = useText();
  const { computers, focusId } = useConnection();
  if (computers.length <= 1) return null;
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.row} style={styles.wrap}>
      {computers.map((item) => {
        const selected = item.id === focusId;
        const name = item.paired.desktop.name || t("settingsComputer");
        const dot = item.state === "online" ? palette.success : item.state === "connecting" ? palette.wait : palette.danger;
        return (
          <Pressable
            key={item.id}
            accessibilityRole="tab"
            accessibilityLabel={name}
            accessibilityState={{ selected }}
            onPress={() => {
              if (!selected) hapticSelect();
              connection.focus(item.id);
            }}
            style={({ pressed }) => [
              styles.chip,
              {
                backgroundColor: selected ? palette.ink : pressed ? palette.fill : palette.surface,
                borderColor: selected ? palette.ink : palette.border,
              },
            ]}
          >
            <PulseDot color={dot} size={7} active={item.state === "online"} />
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.text, { color: selected ? palette.onInk : palette.text }]}>
              {name}
            </Text>
          </Pressable>
        );
      })}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  wrap: { flexGrow: 0, marginBottom: 4 },
  row: { paddingHorizontal: 16, paddingBottom: 6, gap: 8, alignItems: "center" },
  chip: { flexDirection: "row", alignItems: "center", gap: 7, minHeight: 44, paddingHorizontal: 14, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, maxWidth: 200 },
  dot: { width: 7, height: 7, borderRadius: 3.5, flexShrink: 0 },
  text: { fontSize: 13.5, fontWeight: "600", flexShrink: 1 },
});
