import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { DiffLines } from "../session/DiffLines.tsx";
import { CARD_LINES } from "./approvalGate.ts";
import type { DetailField } from "./approvalDetail.ts";
import { ApprovalMeasure } from "./ApprovalMeasure.tsx";
import type { ApprovalView } from "./useApprovalView.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const FONT = 12.5;
const LINE = 18;
const INSET = 12;

export const CARD_FONT = FONT;
export const CARD_INSET = INSET;

function Fields({ fields, titled }: { fields: DetailField[]; titled: boolean }) {
  const palette = useTheme();
  const t = useText();
  if (!fields.length) return null;
  return (
    <View style={styles.fields}>
      {titled ? <Text style={[styles.title, { color: palette.textMuted }]}>{t("approvalParams")}</Text> : null}
      {fields.map((field, index) => (
        <View key={index} style={styles.field}>
          <Text style={[styles.key, { color: field.risky ? palette.danger : palette.textMuted }]}>
            {field.risky ? `⚠ ${field.key} · ${t("approvalRisky")}` : field.key}
          </Text>
          <Text selectable style={[styles.code, { color: field.risky ? palette.danger : palette.text }]}>
            {field.value}
          </Text>
        </View>
      ))}
    </View>
  );
}

export function ApprovalBody({ view }: { view: ApprovalView }) {
  const palette = useTheme();
  const t = useText();
  const { detail } = view;
  const full = view.expanded || (view.fit && !detail.invisible);
  const empty = detail.path === null && detail.diff === null && detail.main === null && !detail.fields.length;
  const content = (
    <>
      {detail.path !== null ? (
        <Text selectable style={[styles.path, { color: palette.text }]}>
          {detail.path}
        </Text>
      ) : null}
      {detail.kind === "write" ? <Text style={[styles.title, { color: palette.wait }]}>{t("approvalWholeFile")}</Text> : null}
      {detail.diff ? detail.diff.length ? <DiffLines lines={detail.diff} escaped /> : <Text style={[styles.title, { color: palette.textMuted }]}>{t("approvalNoChange")}</Text> : null}
      {detail.main !== null ? (
        <Text selectable style={[styles.code, { color: palette.text }]}>
          {detail.main}
        </Text>
      ) : null}
      {empty ? <Text style={[styles.title, { color: palette.textMuted }]}>{t("approvalNoContent")}</Text> : null}
      {full ? <Fields fields={detail.fields} titled={detail.kind !== "params"} /> : null}
    </>
  );
  return (
    <View style={[styles.box, { backgroundColor: palette.group }]}>
      <ApprovalMeasure view={view} style={styles.measure} />
      {full ? content : <View style={styles.clip}>{content}</View>}
      {detail.invisible ? <Text style={[styles.note, { color: palette.wait }]}>{t("approvalInvisible")}</Text> : null}
      {detail.truncated ? <Text style={[styles.note, { color: palette.danger }]}>{t("approvalTruncated")}</Text> : null}
      {!full ? (
        <Pressable accessibilityRole="button" accessibilityLabel={t("approvalOpenFull")} onPress={view.expand} style={styles.more}>
          {view.hidden > 0 ? <Text style={[styles.moreText, { color: palette.textMuted }]}>{t("approvalMoreLines", { n: view.hidden })}</Text> : null}
          {detail.fields.length ? (
            <Text style={[styles.moreText, { color: detail.fields.some((field) => field.risky) ? palette.danger : palette.textMuted }]}>
              {t("approvalMoreParams", { names: detail.fields.map((field) => field.key).join(", ") })}
            </Text>
          ) : null}
          <Text style={[styles.moreLink, { color: palette.text }]}>{t("approvalOpenFull")}</Text>
        </Pressable>
      ) : view.expanded && !view.fit ? (
        <Pressable accessibilityRole="button" onPress={view.collapse} style={styles.more}>
          <Text style={[styles.moreLink, { color: palette.textMuted }]}>{t("sessionShowLess")}</Text>
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  box: { borderRadius: 14, paddingHorizontal: INSET, paddingVertical: 10, gap: 6 },
  clip: { maxHeight: CARD_LINES * LINE, overflow: "hidden", gap: 6 },
  path: { fontFamily: MONO, fontSize: FONT, lineHeight: LINE, fontWeight: "700" },
  code: { fontFamily: MONO, fontSize: FONT, lineHeight: LINE },
  measure: { fontFamily: MONO, fontSize: FONT, lineHeight: LINE, paddingHorizontal: INSET },
  title: { fontSize: 12.5, fontWeight: "700" },
  note: { fontSize: 12.5, lineHeight: 17, fontWeight: "600" },
  fields: { gap: 6 },
  field: { gap: 1 },
  key: { fontSize: 12, fontWeight: "700" },
  more: { minHeight: 44, justifyContent: "center", gap: 2 },
  moreText: { fontSize: 12.5, lineHeight: 17 },
  moreLink: { fontSize: 13, fontWeight: "700" },
});
