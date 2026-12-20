import { useState } from "react";
import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { animateLayout } from "../motion.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { resolveSessionErrorDisplay } from "./failureReasonText.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export function ErrorBlockView({ message, failureReason }: { message: string; failureReason?: string | null }) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const [expanded, setExpanded] = useState(false);
  const resolved = resolveSessionErrorDisplay(message, failureReason);

  if (!resolved.summaryKey) {
    return <Text style={[styles.note, { color: palette.danger }]}>{resolved.rawText || message}</Text>;
  }

  const summary = t(resolved.summaryKey);
  const showToggle = Boolean(resolved.detail && resolved.detail !== summary);

  return (
    <View style={styles.wrap}>
      <Text style={[styles.note, { color: palette.danger }]}>{summary}</Text>
      {showToggle ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={expanded ? t("failureDetailHide") : t("failureDetailShow")}
          accessibilityState={{ expanded }}
          onPress={() => {
            animateLayout(reduced);
            setExpanded((prev) => !prev);
          }}
          style={({ pressed }) => [styles.toggle, pressed ? styles.pressed : null]}
        >
          <Text style={[styles.toggleText, { color: palette.textMuted }]}>
            {expanded ? t("failureDetailHide") : t("failureDetailShow")}
          </Text>
          <Icon name={expanded ? "up" : "down"} size={13} color={palette.textMuted} />
        </Pressable>
      ) : null}
      {expanded && resolved.detail ? (
        <Text selectable style={[styles.detail, { color: palette.textMuted, backgroundColor: palette.group }]}>
          {resolved.detail}
        </Text>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 4 },
  note: { fontSize: 13.5, lineHeight: 19, fontWeight: "600" },
  toggle: { flexDirection: "row", alignItems: "center", alignSelf: "flex-start", gap: 4, minHeight: 44, paddingRight: 8, marginVertical: -10 },
  toggleText: { fontSize: 12.5, fontWeight: "600" },
  detail: { fontFamily: MONO, fontSize: 12, lineHeight: 17, paddingHorizontal: 8, paddingVertical: 6, borderRadius: 8, overflow: "hidden", marginTop: 4 },
  pressed: { opacity: 0.65 },
});
