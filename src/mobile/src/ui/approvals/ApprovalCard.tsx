import { useState } from "react";
import { ActivityIndicator, Platform, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { folderName, providerName } from "../agents.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useAgo } from "../useAgo.ts";

export type Approval = {
  id: number;
  kind: "permission" | "question";
  agent: string;
  sessionId: string;
  cwd: string | null;
  toolName: string;
  toolInput: unknown;
  receivedAt: number;
  remoteHost?: string;
  canDecide: boolean;
};

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const KEYS = ["command", "file_path", "path", "url", "pattern", "query", "description", "prompt", "question"];

export function summarize(input: unknown): string {
  if (typeof input === "string") return input;
  if (input && typeof input === "object") {
    const record = input as Record<string, unknown>;
    for (const key of KEYS) if (typeof record[key] === "string" && record[key]) return record[key] as string;
    const questions = record.questions;
    if (Array.isArray(questions) && typeof questions[0]?.question === "string") return questions[0].question;
    return JSON.stringify(input, null, 1);
  }
  return input == null ? "" : String(input);
}

type Props = { item: Approval; computer?: string; busy: boolean; disabled: boolean; onDecide: (decision: "allow" | "deny", message?: string) => void };

export function ApprovalCard({ item, computer, busy, disabled, onDecide }: Props) {
  const palette = useTheme();
  const t = useText();
  const ago = useAgo();
  const place = [computer, providerName(item.agent), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
  const question = item.kind === "question";
  const locked = busy || disabled || !item.canDecide;
  const [reason, setReason] = useState<string | null>(null);
  const [whole, setWhole] = useState(false);
  const trimmed = reason?.trim() ?? "";
  const body = summarize(item.toolInput);
  const long = body.split("\n").length > 8 || body.length > 320;
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.top}>
        <Jellyfish mood="waiting" height={26} light={palette.scheme === "light"} still />
        <View style={styles.main}>
          <Text numberOfLines={1} style={[styles.tool, { color: palette.text }]}>
            {question ? t("approvalQuestion") : item.toolName}
          </Text>
          <Text numberOfLines={1} style={[styles.meta, { color: palette.textMuted }]}>
            {place}
          </Text>
        </View>
        <Text style={[styles.time, { color: palette.subtle }]}>{ago(item.receivedAt)}</Text>
      </View>
      <View style={[styles.code, { backgroundColor: palette.group }]}>
        <Text numberOfLines={whole ? undefined : 8} selectable style={[question ? styles.questionText : styles.codeText, { color: palette.text }]}>
          {body}
        </Text>
        {long ? (
          <Pressable accessibilityRole="button" hitSlop={8} onPress={() => setWhole(!whole)} style={styles.more}>
            <Text style={[styles.moreText, { color: palette.textMuted }]}>{whole ? t("sessionShowLess") : t("approvalShowAll")}</Text>
          </Pressable>
        ) : null}
      </View>
      {question || !item.canDecide ? (
        <Text style={[styles.note, { color: palette.textMuted }]}>{question ? t("approvalAnswerOnComputer") : t("approvalReadOnly")}</Text>
      ) : (
        <View style={styles.row}>
          <Pressable accessibilityRole="button" disabled={locked} onPress={() => onDecide("deny")} style={[styles.button, { backgroundColor: palette.fill, opacity: locked ? 0.5 : 1 }]}>
            <Icon name="close" size={17} color={palette.danger} />
            <Text style={[styles.buttonText, { color: palette.danger }]}>{t("approvalDeny")}</Text>
          </Pressable>
          <Pressable accessibilityRole="button" disabled={locked} onPress={() => onDecide("allow")} style={[styles.button, { backgroundColor: palette.ink, opacity: locked ? 0.5 : 1 }]}>
            {busy ? <ActivityIndicator color={palette.onInk} /> : <Icon name="check" size={17} color={palette.onInk} />}
            <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalAllow")}</Text>
          </Pressable>
        </View>
      )}
      {question || !item.canDecide ? null : reason === null ? (
        <Pressable accessibilityRole="button" disabled={locked} hitSlop={8} onPress={() => setReason("")} style={styles.reasonLink}>
          <Text style={[styles.reasonLinkText, { color: palette.textMuted }]}>{t("approvalDenyWithReason")}</Text>
        </Pressable>
      ) : (
        <View style={styles.reasonBox}>
          <TextInput
            autoFocus
            multiline
            maxLength={2000}
            value={reason}
            onChangeText={setReason}
            placeholder={t("approvalReasonPlaceholder")}
            placeholderTextColor={palette.subtle}
            style={[styles.reasonInput, { backgroundColor: palette.group, color: palette.text }]}
          />
          <View style={styles.row}>
            <Pressable accessibilityRole="button" onPress={() => setReason(null)} style={[styles.button, { backgroundColor: palette.fill }]}>
              <Text style={[styles.buttonText, { color: palette.text }]}>{t("cancel")}</Text>
            </Pressable>
            <Pressable
              accessibilityRole="button"
              disabled={locked || !trimmed}
              onPress={() => onDecide("deny", trimmed)}
              style={[styles.button, { backgroundColor: palette.danger, opacity: locked || !trimmed ? 0.5 : 1 }]}
            >
              <Text style={[styles.buttonText, { color: "#ffffff" }]}>{t("approvalDenySend")}</Text>
            </Pressable>
          </View>
        </View>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, padding: 16, gap: 12 },
  top: { flexDirection: "row", alignItems: "center", gap: 12 },
  main: { flex: 1, minWidth: 0 },
  tool: { fontSize: 16, fontWeight: "700" },
  meta: { fontSize: 12.5, marginTop: 2 },
  time: { fontSize: 12 },
  code: { borderRadius: 14, paddingHorizontal: 12, paddingVertical: 10, gap: 6 },
  more: { alignSelf: "flex-start" },
  moreText: { fontSize: 12.5, fontWeight: "700" },
  codeText: { fontFamily: MONO, fontSize: 12.5, lineHeight: 18 },
  questionText: { fontSize: 15, lineHeight: 21 },
  note: { fontSize: 13, lineHeight: 18 },
  row: { flexDirection: "row", gap: 10 },
  button: { flex: 1, height: 46, borderRadius: 23, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6 },
  buttonText: { fontSize: 15, fontWeight: "700" },
  reasonLink: { alignSelf: "center", paddingVertical: 2 },
  reasonLinkText: { fontSize: 13, fontWeight: "600" },
  reasonBox: { gap: 10 },
  reasonInput: { minHeight: 64, maxHeight: 140, borderRadius: 14, paddingHorizontal: 12, paddingTop: 10, paddingBottom: 10, fontSize: 15, textAlignVertical: "top" },
});
