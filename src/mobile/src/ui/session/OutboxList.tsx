import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import type { OutboxEntry } from "../../core/outbox.ts";
import { sendQueue, stopAndSend } from "../../core/sendQueue.ts";
import { attachmentErrorKey } from "../../core/sessionAttachments.ts";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { replyErrorKey } from "./desktopReply.ts";

function statusKey(entry: OutboxEntry, online: boolean): TextKey {
  if (entry.state === "sending") return entry.attachments?.length ? "attachSendingCount" : "outboxSending";
  if (entry.state === "held") return "outboxHeld";
  if (entry.state === "failed") return "outboxFailed";
  if (!online) return "outboxWaiting";
  if (sendQueue.waitsForUnlock(entry)) return "outboxWaitUnlock";
  if (!sendQueue.waitsForTurn(entry)) return "outboxQueued";
  if (entry.stopping) return "outboxStopping";
  return entry.stopFailed ? "outboxStopFailed" : "outboxAfterTurn";
}

function problemKeyOf(entry: OutboxEntry): TextKey | null {
  if (!entry.problemCode) return null;
  const replyKnown = replyErrorKey(entry.problemCode);
  if (replyKnown) return replyKnown;
  if (entry.attachments?.length) {
    const attKnown = attachmentErrorKey(entry.problemCode);
    if (attKnown !== "attachErrFailed" && attKnown !== "attachErrTooLargeRelay" && attKnown !== "attachErrTooLargeDirect") {
      return attKnown;
    }
  }
  return null;
}

export type OutboxCaps = { canSteer?: boolean; canInterrupt?: boolean } | null | undefined;

export function OutboxList({ entries, online, caps }: { entries: OutboxEntry[]; online: boolean; caps?: OutboxCaps }) {
  const palette = useTheme();
  const t = useText();
  if (!entries.length) return null;
  return (
    <View style={[styles.wrap, { borderTopColor: palette.border, backgroundColor: palette.background }]}>
      {entries.map((entry) => {
        const attCount = entry.attachments?.length ?? 0;
        const primaryText = entry.params.text.trim()
          ? entry.params.text
          : attCount > 0
            ? entry.attachments!.map((item) => item.name).join("、")
            : "";
        const snippet = primaryText.trim().slice(0, 24);
        const action = entry.state === "held" ? { label: t("sessionSend"), run: () => void sendQueue.confirm(entry.id) } : entry.state === "failed" ? { label: t("outboxRetry"), run: () => void sendQueue.retry(entry.id) } : null;
        const known = entry.state === "failed" ? problemKeyOf(entry) : null;
        const problem = known ? t(known) : entry.problem;
        const attTag = attCount > 0 ? t("attachCountTag", { count: attCount }) : null;
        const statusText = t(statusKey(entry, online));
        const baseNote = attTag && entry.params.text.trim() ? `${attTag} · ${statusText}` : statusText;
        const note = entry.state === "failed" && problem && problem !== "FAILED" ? `${baseNote} · ${problem}` : baseNote;
        const waiting = online && entry.state === "queued" && sendQueue.waitsForTurn(entry) && !sendQueue.waitsForUnlock(entry) && !entry.stopping;
        const nowActions = waiting
          ? [
              ...(caps?.canSteer ? [{ key: "steer", label: t("outboxSteerNow"), run: () => void sendQueue.steer(entry.id) }] : []),
              ...(caps?.canInterrupt ? [{ key: "stop", label: t("outboxStopAndSend"), run: () => void stopAndSend(entry) }] : []),
            ]
          : [];
        return (
          <View key={entry.id} style={[styles.row, { backgroundColor: palette.surface, borderColor: entry.state === "failed" ? palette.danger : palette.border }]}>
            <View style={styles.main}>
              <Text numberOfLines={2} style={[styles.text, { color: palette.text }]}>
                {primaryText}
              </Text>
              <Text style={[styles.note, { color: entry.state === "failed" ? palette.danger : palette.textMuted }]}>
                {note}
              </Text>
              {nowActions.length ? (
                <View style={styles.nowRow}>
                  {nowActions.map((item) => (
                    <Pressable key={item.key} accessibilityRole="button" accessibilityLabel={snippet ? `${item.label}：${snippet}` : item.label} onPress={item.run} style={[styles.nowBtn, { borderColor: palette.border, backgroundColor: palette.background }]}>
                      <Text style={[styles.nowText, { color: palette.text }]}>{item.label}</Text>
                    </Pressable>
                  ))}
                </View>
              ) : null}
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
  nowRow: { flexDirection: "row", flexWrap: "wrap", gap: 8, marginTop: 6 },
  nowBtn: { minHeight: 44, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, alignItems: "center", justifyContent: "center" },
  nowText: { fontSize: 12.5, fontWeight: "600" },
});
