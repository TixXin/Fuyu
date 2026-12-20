import { Pressable, StyleSheet, Text, View } from "react-native";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import type { RegStatus } from "../../push/registrar.ts";
import { PUSH_KIND_NAMES, type KindSwitches, type PushKindName } from "../../push/prefs.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { SwitchRow } from "./SwitchRow.tsx";
import { canRetry, statusKey } from "./status.ts";

const KIND_COPY: Record<PushKindName, { title: TextKey; hint: TextKey }> = {
  approval: { title: "pushKindApproval", hint: "pushKindApprovalHint" },
  attention: { title: "pushKindAttention", hint: "pushKindAttentionHint" },
  done: { title: "pushKindDoneTitle", hint: "pushKindDoneHint" },
  error: { title: "pushKindErrorTitle", hint: "pushKindErrorHint" },
};

export function ComputerPushCard({
  name,
  enabled,
  status,
  switches,
  mutedCount = 0,
  onKind,
  onRetry,
  onClearMuted,
}: {
  name: string;
  enabled: boolean;
  status: RegStatus | undefined;
  switches: KindSwitches;
  mutedCount?: number;
  onKind: (kind: PushKindName, on: boolean) => void;
  onRetry: () => void;
  onClearMuted?: () => void;
}) {
  const palette = useTheme();
  const t = useText();
  const key = statusKey(status, enabled);
  const date = status?.expiresAt ? new Date(status.expiresAt).toLocaleDateString() : "";
  const mutedLabel = mutedCount === 1 ? t("pushMutedSessionsOne") : t("pushMutedSessionsCount", { count: mutedCount });
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Text numberOfLines={2} style={[styles.name, { color: palette.text }]}>
        {name}
      </Text>
      <View style={styles.statusRow}>
        <Text style={[styles.status, { color: status?.state === "failed" || status?.state === "rejected" ? palette.danger : palette.textMuted }]}>{t(key, { date })}</Text>
        {enabled && canRetry(status) ? (
          <Pressable accessibilityLabel={`${name}，${t("pushRetry")}`} accessibilityRole="button" onPress={onRetry} style={styles.action}>
            <Text style={{ color: palette.text, fontSize: font.body, fontWeight: "600" }}>{t("pushRetry")}</Text>
          </Pressable>
        ) : null}
      </View>
      {PUSH_KIND_NAMES.map((kind) => (
        <SwitchRow
          key={kind}
          title={t(KIND_COPY[kind].title)}
          hint={t(KIND_COPY[kind].hint)}
          accessibilityLabel={`${name}，${t(KIND_COPY[kind].title)}`}
          value={switches[kind]}
          disabled={!enabled}
          onChange={(on) => onKind(kind, on)}
        />
      ))}
      {mutedCount > 0 && onClearMuted ? (
        <View style={[styles.mutedBlock, { borderTopColor: palette.border }]}>
          <View style={styles.mutedRow}>
            <Text style={[styles.mutedText, { color: palette.textMuted }]}>{mutedLabel}</Text>
            <Pressable
              accessibilityLabel={t("pushClearMutedA11y", { computer: name })}
              accessibilityRole="button"
              onPress={onClearMuted}
              style={styles.action}
            >
              <Text style={{ color: palette.accent, fontSize: font.body, fontWeight: "600" }}>{t("pushClearMuted")}</Text>
            </Pressable>
          </View>
          <Text style={[styles.mutedText, { color: palette.textMuted }]}>{t("pushMutedApprovalNote")}</Text>
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.xs },
  name: { fontSize: font.title, fontWeight: "600" },
  statusRow: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: space.md, marginBottom: space.xs },
  status: { flex: 1, minWidth: 160, fontSize: font.caption, lineHeight: 17 },
  mutedBlock: { gap: space.xs, marginTop: space.xs, paddingTop: space.sm, borderTopWidth: StyleSheet.hairlineWidth },
  mutedRow: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: space.sm },
  mutedText: { fontSize: font.caption, lineHeight: 18 },
  action: { minHeight: 44, minWidth: 44, alignItems: "center", justifyContent: "center", paddingHorizontal: space.sm },
});
