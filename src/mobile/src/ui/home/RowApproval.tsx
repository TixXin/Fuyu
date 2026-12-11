import { ActivityIndicator, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { summarize, type Approval } from "../approvals/ApprovalCard.tsx";
import { Icon } from "../Icon.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

type Props = { item: Approval; more: number; busy: boolean; disabled: boolean; onDecide: (decision: "allow" | "deny") => void };

export function RowApproval({ item, more, busy, disabled, onDecide }: Props) {
  const palette = useTheme();
  const t = useText();
  const locked = busy || disabled;
  return (
    <View style={[styles.wrap, { borderTopColor: palette.border }]}>
      <Text numberOfLines={2} style={[styles.cmd, { color: palette.text, backgroundColor: palette.group }]}>
        {summarize(item.toolInput)}
      </Text>
      <View style={styles.acts}>
        <Text numberOfLines={1} style={[styles.tool, { color: palette.textMuted }]}>
          {more > 0 ? t("rowApproveMore", { n: more }) : item.toolName}
        </Text>
        <Pressable accessibilityRole="button" accessibilityLabel={t("approvalDeny")} disabled={locked} onPress={() => onDecide("deny")} style={[styles.button, { borderColor: palette.border, opacity: locked ? 0.5 : 1 }]}>
          <Text style={[styles.buttonText, { color: palette.danger }]}>{t("approvalDeny")}</Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel={t("approvalAllow")} disabled={locked} onPress={() => onDecide("allow")} style={[styles.button, styles.ok, { backgroundColor: palette.ink, opacity: locked ? 0.5 : 1 }]}>
          {busy ? <ActivityIndicator size="small" color={palette.onInk} /> : <Icon name="check" size={14} color={palette.onInk} />}
          <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalAllow")}</Text>
        </Pressable>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingTop: 10, paddingBottom: 12, gap: 8 },
  cmd: { fontFamily: MONO, fontSize: 12, lineHeight: 17, borderRadius: 10, paddingHorizontal: 10, paddingVertical: 7, overflow: "hidden" },
  acts: { flexDirection: "row", alignItems: "center", gap: 8 },
  tool: { flex: 1, minWidth: 0, fontSize: 12 },
  button: { height: 34, paddingHorizontal: 14, borderRadius: 17, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center", flexDirection: "row", gap: 5 },
  ok: { borderWidth: 0 },
  buttonText: { fontSize: 13.5, fontWeight: "700" },
});
