import { memo } from "react";
import { Platform, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { radius } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { DiffLines } from "./DiffLines.tsx";
import { shownPath } from "./editsPath.ts";
import type { SessionEdit } from "./sessionEdits.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

function clock(timestamp: number | undefined): string | null {
  if (typeof timestamp !== "number" || !Number.isFinite(timestamp) || timestamp <= 0) return null;
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return null;
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

type Props = { edit: SessionEdit; index: number; path: string; tag: string };

function EditCardView({ edit, index, path, tag }: Props) {
  const palette = useTheme();
  const t = useText();
  const time = clock(edit.timestamp);
  return (
    <View style={[styles.editCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.editHead}>
        <Text accessibilityRole="header" style={[styles.editTitle, { color: palette.text }]}>
          {time ? t("editsOrdinalTime", { n: index + 1, time }) : t("editsOrdinal", { n: index + 1 })}
        </Text>
        <Text style={styles.headCounts}>
          <Text style={{ color: palette.success }}>{`+${edit.added}`}</Text>
          <Text style={{ color: palette.danger }}>{` −${edit.removed}`}</Text>
        </Text>
      </View>
      {edit.from ? (
        <Text selectable style={[styles.opText, { color: palette.wait }]}>
          {t("editsMoveLine", { from: shownPath(edit.from, edit.fromTag), to: shownPath(path, tag) })}
        </Text>
      ) : null}
      {edit.op && edit.op !== "update" ? (
        <Text style={[styles.opText, { color: edit.op === "add" ? palette.success : palette.danger }]}>{edit.op === "add" ? t("editsOpAdd") : t("editsOpDelete")}</Text>
      ) : null}
      {edit.lines.length > 0 ? (
        <ScrollView horizontal nestedScrollEnabled style={[styles.diff, { backgroundColor: palette.group }]} contentContainerStyle={styles.diffInner}>
          <DiffLines lines={edit.lines} />
        </ScrollView>
      ) : edit.hidden === 0 ? (
        <Text style={[styles.cardBody, { color: palette.textMuted }]}>{t("editsEmptyEdit")}</Text>
      ) : null}
      {edit.hidden > 0 ? <Text style={[styles.note, { color: palette.textMuted }]}>{t("editsHiddenLines", { count: edit.hidden })}</Text> : null}
      {edit.truncated ? <Text style={[styles.note, { color: palette.wait }]}>{t("editsTruncated")}</Text> : null}
    </View>
  );
}

export const EditCard = memo(EditCardView);

const styles = StyleSheet.create({
  editCard: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 8 },
  editHead: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 10 },
  editTitle: { flex: 1, fontSize: 13.5, fontWeight: "700" },
  headCounts: { fontFamily: MONO, fontSize: 12.5, fontWeight: "700", fontVariant: ["tabular-nums"] },
  opText: { fontSize: 12.5, fontWeight: "700" },
  diff: { borderRadius: 8 },
  diffInner: { padding: 8 },
  cardBody: { fontSize: 14, lineHeight: 20 },
  note: { fontSize: 12.5, lineHeight: 18 },
});
