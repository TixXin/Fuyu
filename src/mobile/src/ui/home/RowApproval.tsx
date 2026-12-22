import { useMemo } from "react";
import { ActivityIndicator, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import type { Approval } from "../approvals/ApprovalCard.tsx";
import { ApprovalMeasure } from "../approvals/ApprovalMeasure.tsx";
import { INLINE_LINES } from "../approvals/approvalGate.ts";
import { QuestionForm } from "../approvals/QuestionForm.tsx";
import { readQuestions } from "../approvals/questionModel.ts";
import type { ApprovalDecisionChoice, DecideOptions } from "../approvals/sessionAllow.ts";
import { useApprovalView } from "../approvals/useApprovalView.ts";
import { useTapGuard } from "../approvals/useTapGuard.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticSuccess, hapticTap, hapticWarn } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { useLayoutMetrics } from "../layout.ts";
import { useScreenGuard } from "../useScreenGuard.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const FONT = 12;
const INSET = 10;

type Props = {
  item: Approval;
  more: number;
  busy: boolean;
  disabled: boolean;
  onDecide: (decision: ApprovalDecisionChoice, options?: DecideOptions) => void;
  onOpen: () => void;
};

export function RowApproval({ item, more, busy, disabled, onDecide, onOpen }: Props) {
  useScreenGuard();
  const palette = useTheme();
  const t = useText();
  const layout = useLayoutMetrics();
  const parsedQuestions = useMemo(
    () => (item.kind === "question" && item.canDecide ? readQuestions(item.questions) : null),
    [item.kind, item.canDecide, item.questions],
  );
  const view = useApprovalView(item, INLINE_LINES, FONT, INSET, true);
  const guard = useTapGuard(view.tapKey, busy);
  const locked = busy || disabled;
  const held = locked || !guard.ready;
  if (parsedQuestions) {
    return (
      <View ref={guard.viewRef} collapsable={false} onLayout={guard.onLayout} style={[styles.wrap, { borderTopColor: palette.border }]}>
        <Text numberOfLines={item.remoteHost ? 3 : 1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tool, { color: palette.textMuted }]}>
          {[more > 0 ? t("rowApproveMore", { n: more }) : t("approvalQuestion"), item.remoteHost].filter(Boolean).join(" · ")}
        </Text>
        <QuestionForm
          item={item}
          questions={parsedQuestions}
          limit={INLINE_LINES}
          inline
          busy={busy}
          disabled={disabled}
          onAnswer={(answers) => onDecide("answer", { answers })}
        />
      </View>
    );
  }
  const { detail } = view;
  const risky = detail.fields.filter((field) => field.risky);
  const gate = view.gate;
  const shown = view.fit && !detail.invisible;
  const note = detail.truncated
    ? { text: t("approvalTruncated"), color: palette.danger }
    : detail.invisible
      ? { text: t("approvalInvisible"), color: palette.wait }
      : !shown && view.hidden > 0
        ? { text: t("approvalMoreLines", { n: view.hidden }), color: palette.wait }
        : risky.length
          ? { text: `⚠ ${risky.map((field) => field.key).join(", ")} · ${t("approvalRisky")}`, color: palette.danger }
          : null;
  return (
    <View ref={guard.viewRef} collapsable={false} onLayout={guard.onLayout} style={[styles.wrap, { borderTopColor: palette.border }]}>
      <View>
        <ApprovalMeasure view={view} style={styles.measure} />
        <Text numberOfLines={shown ? undefined : INLINE_LINES} style={[styles.cmd, { color: palette.text, backgroundColor: palette.group }]}>
          {view.text || t("approvalNoContent")}
        </Text>
      </View>
      {note ? <Text style={[styles.note, { color: note.color }]}>{note.text}</Text> : null}
      <View style={[styles.acts, layout.singleColumn ? styles.actsStack : null]}>
        <Text numberOfLines={item.remoteHost ? 3 : 1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tool, layout.singleColumn ? styles.toolStack : null, { color: palette.textMuted }]}>
          {[more > 0 ? t("rowApproveMore", { n: more }) : item.toolName, item.remoteHost].filter(Boolean).join(" · ")}
        </Text>
        <View style={[styles.buttons, layout.singleColumn ? styles.buttonsStack : null]}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("a11yDenyTool", { tool: item.toolName })}
            disabled={held}
            onPress={() =>
              guard.tap(() => {
                hapticWarn();
                onDecide("deny");
              })
            }
            style={({ pressed }) => [styles.button, layout.singleColumn ? styles.buttonFull : null, { borderColor: palette.border, opacity: held ? 0.5 : pressed ? 0.78 : 1 }]}
          >
            <Text style={[styles.buttonText, { color: palette.danger }]}>{t("approvalDeny")}</Text>
          </Pressable>
          {gate === "approve" ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("a11yAllowTool", { tool: item.toolName })}
              disabled={held}
              onPress={() =>
                guard.tap(() => {
                  hapticSuccess();
                  onDecide("allow");
                })
              }
              style={({ pressed }) => [styles.button, styles.ok, layout.singleColumn ? styles.buttonFull : null, { backgroundColor: palette.ink, opacity: held ? 0.5 : pressed ? 0.85 : 1 }]}
            >
              {busy ? <ActivityIndicator size="small" color={palette.onInk} /> : <Icon name="check" size={14} color={palette.onInk} />}
              <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalAllow")}</Text>
            </Pressable>
          ) : gate === "expand" ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("a11yOpenTool", { tool: item.toolName })}
              onPress={() => {
                hapticTap();
                onOpen();
              }}
              style={({ pressed }) => [styles.button, styles.ok, layout.singleColumn ? styles.buttonFull : null, { backgroundColor: palette.ink, opacity: pressed ? 0.85 : 1 }]}
            >
              <Icon name="right" size={14} color={palette.onInk} />
              <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalOpenFull")}</Text>
            </Pressable>
          ) : null}
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingTop: 10, paddingBottom: 12, gap: 8 },
  cmd: { fontFamily: MONO, fontSize: FONT, lineHeight: 17, borderRadius: 10, paddingHorizontal: INSET, paddingVertical: 7, overflow: "hidden" },
  measure: { fontFamily: MONO, fontSize: FONT, lineHeight: 17, paddingHorizontal: INSET },
  note: { fontSize: 12.5, lineHeight: 17, fontWeight: "600" },
  acts: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8 },
  actsStack: { flexDirection: "column", alignItems: "stretch" },
  tool: { flex: 1, minWidth: 64, fontSize: 12 },
  toolStack: { flex: 0, width: "100%" },
  buttons: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8 },
  buttonsStack: { flexDirection: "column", alignItems: "stretch" },
  button: { minHeight: 44, paddingHorizontal: 16, paddingVertical: 8, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center", flexDirection: "row", gap: 5 },
  buttonFull: { width: "100%" },
  ok: { borderWidth: 0 },
  buttonText: { fontSize: 13.5, fontWeight: "700", textAlign: "center" },
});
