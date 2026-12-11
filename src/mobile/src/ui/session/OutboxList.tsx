import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import type { OutboxEntry } from "../../core/outbox.ts";
import { sendQueue } from "../../core/sendQueue.ts";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

function statusKey(entry: OutboxEntry, online: boolean): TextKey {
  if (entry.state === "sending") return "outboxSending";
  if (entry.state === "held") return "outboxHeld";
  if (entry.state === "failed") return "outboxFailed";
  if (!online) return "outboxWaiting";
  return sendQueue.waitsForTurn(entry) ? "outboxAfterTurn" : "outboxQueued";
}

export function OutboxList({ entries, online }: { entries: OutboxEntry[]; online: boolean }) {
  const palette = useTheme();
  const t = useText();
  if (!entries.length) return null;
  return (
    <View style={[styles.wrap, { borderTopColor: palette.border, backgroundColor: palette.background }]}>
      {entries.map((entry) => {
        const action = entry.state === "held" ? { label: t("sessionSend"), run: () => void sendQueue.confirm(entry.id) } : entry.state === "failed" ? { label: t("outboxRetry"), run: () => void sendQueue.retry(entry.id) } : null;
        const note = entry.state === "failed" && entry.problem && entry.problem !== "FAILED" ? `${t(statusKey(entry, online))} · ${entry.problem}` : t(statusKey(entry, online));
        return (
          <View key={entry.id} style={[styles.row, { backgroundColor: palette.surface, borderColor: entry.state === "failed" ? palette.danger : palette.border }]}>
            <View style={styles.main}>
              <Text numberOfLines={2} style={[styles.text, { color: palette.text }]}>
                {entry.params.text}
              </Text>
              <Text numberOfLines={2} style={[styles.note, { color: entry.state === "failed" ? palette.danger : palette.textMuted }]}>
                {note}
              </Text>
            </View>
            {entry.state === "sending" ? <ActivityIndicator color={palette.textMuted} /> : null}
            {action ? (
              <Pressable accessibilityRole="button" hitSlop={8} disabled={!online} onPress={action.run} style={[styles.action, { backgroundColor: palette.ink, opacity: online ? 1 : 0.4 }]}>
                <Text style={[styles.actionText, { color: palette.onInk }]}>{action.label}</Text>
              </Pressable>
            ) : null}
            {entry.state === "sending" ? null : (
              <Pressable accessibilityRole="button" accessibilityLabel={t("outboxCancel")} hitSlop={8} onPress={() => sendQueue.cancel(entry.id)}>
                <Icon name="close" size={16} color={palette.subtle} />
              </Pressable>
            )}
          </View>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingTop: 8, gap: 6 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingVertical: 8, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0 },
  text: { fontSize: 14 },
  note: { fontSize: 12, marginTop: 2 },
  action: { borderRadius: 12, paddingHorizontal: 10, paddingVertical: 5 },
  actionText: { fontSize: 12.5, fontWeight: "700" },
});
