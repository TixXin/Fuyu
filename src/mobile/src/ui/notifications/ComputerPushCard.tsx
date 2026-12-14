import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { RegStatus } from "../../push/registrar.ts";
import { PUSH_KIND_NAMES, type KindSwitches, type PushKindName } from "../../push/prefs.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { SwitchRow } from "./SwitchRow.tsx";
import { canRetry, statusKey } from "./status.ts";

const KIND_KEYS = { approval: "pushKindApproval", done: "pushKindDone", error: "pushKindError" } as const;

export function ComputerPushCard({ name, enabled, status, switches, onKind, onRetry }: { name: string; enabled: boolean; status: RegStatus | undefined; switches: KindSwitches; onKind: (kind: PushKindName, on: boolean) => void; onRetry: () => void }) {
  const palette = useTheme();
  const t = useText();
  const key = statusKey(status, enabled);
  const date = status?.expiresAt ? new Date(status.expiresAt).toLocaleDateString() : "";
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Text numberOfLines={1} style={[styles.name, { color: palette.text }]}>
        {name}
      </Text>
      <View style={styles.statusRow}>
        <Text style={[styles.status, { color: status?.state === "failed" || status?.state === "rejected" ? palette.danger : palette.textMuted }]}>{t(key, { date })}</Text>
        {enabled && canRetry(status) ? (
          <Pressable accessibilityLabel={`${name}，${t("pushRetry")}`} accessibilityRole="button" onPress={onRetry} style={styles.retry}>
            <Text style={{ color: palette.text, fontSize: font.body, fontWeight: "600" }}>{t("pushRetry")}</Text>
          </Pressable>
        ) : null}
      </View>
      {PUSH_KIND_NAMES.map((kind) => (
        <SwitchRow key={kind} title={t(KIND_KEYS[kind])} accessibilityLabel={`${name}，${t(KIND_KEYS[kind])}`} value={switches[kind]} disabled={!enabled} onChange={(on) => onKind(kind, on)} />
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.xs },
  name: { fontSize: font.title, fontWeight: "600" },
  statusRow: { flexDirection: "row", alignItems: "center", gap: space.md, marginBottom: space.xs },
  status: { flex: 1, fontSize: font.caption, lineHeight: 17 },
  retry: { minHeight: 44, minWidth: 44, alignItems: "center", justifyContent: "center", paddingHorizontal: space.sm },
});
