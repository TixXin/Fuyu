import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import type { OutboxEntry } from "../../core/outbox.ts";
import { sendQueue } from "../../core/sendQueue.ts";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { replyErrorKey } from "./desktopReply.ts";

function statusKey(entry: OutboxEntry, online: boolean): TextKey {
  if (entry.state === "sending") return "outboxSending";
  if (entry.state === "held") return "outboxHeld";
  if (entry.state === "failed") return "outboxFailed";
  if (!online) return "outboxWaiting";
  if (sendQueue.waitsForUnlock(entry)) return "outboxWaitUnlock";
  return sendQueue.waitsForTurn(entry) ? "outboxAfterTurn" : "outboxQueued";
}

export function OutboxList({ entries, online }: { entries: OutboxEntry[]; online: boolean }) {
  const palette = useTheme();
  const t = useText();
  if (!entries.length) return null;
  return (
    <View style={[styles.wrap, { borderTopColor: palette.border, backgroundColor: palette.background }]}>
      {entries.map((entry) => {
        const snippet = entry.params.text.trim().slice(0, 24);
        const action = entry.state === "held" ? { label: t("sessionSend"), run: () => void sendQueue.confirm(entry.id) } : entry.state === "failed" ? { label: t("outboxRetry"), run: () => void sendQueue.retry(entry.id) } : null;
        const known = entry.state === "failed" ? replyErrorKey(entry.problemCode) : null;
        const problem = known ? t(known) : entry.problem;
        const note = entry.state === "failed" && problem && problem !== "FAILED" ? `${t(statusKey(entry, online))} · ${problem}` : t(statusKey(entry, online));
        return (
          <View key={entry.id} style={[styles.row, { backgroundColor: palette.surface, borderColor: entry.state === "failed" ? palette.danger : palette.border }]}>
            <View style={styles.main}>
              <Text numberOfLines={2} style={[styles.text, { color: palette.text }]}>
                {entry.params.text}
              </Text>
              <Text style={[styles.note, { color: entry.state === "failed" ? palette.danger : palette.textMuted }]}>
                {note}
              </Text>
            </View>
            {entry.state === "sending" ? <ActivityIndicator color={palette.textMuted} /> : null}
            {action ? (
              <Pressable accessibilityRole="button" accessibilityLabel={snippet ? `${action.label}：${snippet}` : action.label} disabled={!online} onPress={action.run} style={[styles.action, { backgroundColor: palette.ink, opacity: online ? 1 : 0.4 }]}>
                <Text style={[styles.actionText, { color: palette.onInk }]}>{action.label}</Text>
              </Pressable>
            ) : null}
            {entry.state === "sending" ? null : (
              <Pressable accessibilityRole="button" accessibilityLabel={snippet ? `${t("outboxCancel")}：${snippet}` : t("outboxCancel")} onPress={() => sendQueue.cancel(entry.id)} style={styles.cancelBtn}>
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
  row: { flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 12, paddingRight: 4, paddingVertical: 6, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0 },
  text: { fontSize: 14 },
  note: { fontSize: 12, marginTop: 2 },
  action: { minHeight: 44, minWidth: 44, borderRadius: 22, paddingHorizontal: 14, paddingVertical: 8, alignItems: "center", justifyContent: "center" },
  actionText: { fontSize: 12.5, fontWeight: "700" },
  cancelBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
});
