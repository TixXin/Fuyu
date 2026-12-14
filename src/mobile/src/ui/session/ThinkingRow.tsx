import { useState } from "react";
import { Pressable, ScrollView, StyleSheet, Text } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

export function ThinkingRow({ summary }: { summary: string }) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  const first = summary.split("\n").find((line) => line.trim())?.trim() ?? "";
  return (
    <>
      <Pressable accessibilityRole="button" accessibilityLabel={t("sessionThought")} accessibilityState={{ expanded: open }} onPress={() => setOpen(!open)} style={styles.head}>
        <Text numberOfLines={1} style={[styles.headText, { color: palette.textMuted }]}>
          <Text style={styles.label}>{t("sessionThought")}</Text>
          {open ? "" : `  ${first}`}
        </Text>
        <Icon name={open ? "down" : "right"} size={13} color={palette.subtle} />
      </Pressable>
      {open ? (
        <ScrollView nestedScrollEnabled style={styles.scroll}>
          <Text selectable style={[styles.body, { color: palette.textMuted }]}>
            {summary}
          </Text>
        </ScrollView>
      ) : null}
    </>
  );
}

const styles = StyleSheet.create({
  head: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 44 },
  headText: { flex: 1, minWidth: 0, fontSize: 13, fontStyle: "italic" },
  label: { fontWeight: "700", fontStyle: "normal" },
  scroll: { maxHeight: 240 },
  body: { fontSize: 13, lineHeight: 19, fontStyle: "italic" },
});
