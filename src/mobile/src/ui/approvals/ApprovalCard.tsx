import { useState, useMemo } from "react";
import { ActivityIndicator, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { folderName, providerName } from "../agents.ts";
import { confirmAction } from "../confirm.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { hapticSuccess, hapticTap, hapticWarn } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useLayoutMetrics } from "../layout.ts";
import { animateLayout } from "../motion.ts";
import { useAgo } from "../useAgo.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { useScreenGuard } from "../useScreenGuard.ts";
import { CARD_LINES } from "./approvalGate.ts";
import { ApprovalBody, CARD_FONT, CARD_INSET } from "./ApprovalBody.tsx";
import { QuestionForm } from "./QuestionForm.tsx";
import { buildQuestionViewModel, readQuestions, type ApprovalQuestion } from "./questionModel.ts";
import { useApprovalView } from "./useApprovalView.ts";
import { useTapGuard } from "./useTapGuard.ts";
import {
  buildSessionAllowConfirm,
  readSessionAllow,
  sessionAllowScope,
  type ApprovalDecisionChoice,
  type DecideOptions,
  type SessionAllow,
} from "./sessionAllow.ts";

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
  sessionAllow?: SessionAllow;
  questions?: ApprovalQuestion[];
};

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

type Props = {
  item: Approval;
  computer?: string;
  computerLabel?: string;
  sessionTitle?: string;
  busy: boolean;
  disabled: boolean;
  onDecide: (decision: ApprovalDecisionChoice, options?: DecideOptions) => void;
  onNoteFocus?: () => void;
};

export function ApprovalCard({ item, computer, computerLabel, sessionTitle, busy, disabled, onDecide, onNoteFocus }: Props) {
  useScreenGuard();
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const ago = useAgo();
  const reduced = useReducedMotion();
  const { singleColumn } = useLayoutMetrics();
  const rowStyle = [styles.row, singleColumn ? styles.rowStack : null];
  const buttonStyle = [styles.button, singleColumn ? styles.buttonStack : null];
  const tool = item.toolName;
  const place = [computer, providerName(item.agent), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
  const question = item.kind === "question";
  const parsedQuestions = useMemo(() => (question ? readQuestions(item.questions) : null), [question, item.questions]);
  const readOnlyQuestionModel = useMemo(
    () => (parsedQuestions && !item.canDecide ? buildQuestionViewModel(parsedQuestions, { toolInput: item.toolInput, item }) : null),
    [parsedQuestions, item],
  );
  const locked = busy || disabled || !item.canDecide;
  const [reason, setReason] = useState<string | null>(null);
  const [whole, setWhole] = useState(false);
  const trimmed = reason?.trim() ?? "";
  const body = summarize(item.toolInput);
  const long = body.split("\n").length > 8 || body.length > 320;
  const view = useApprovalView(item, CARD_LINES, CARD_FONT, CARD_INSET);
  const guard = useTapGuard(view.tapKey, busy);
  const held = locked || !guard.ready;
  const sessionAllow = question || !item.canDecide || view.gate !== "approve" ? null : readSessionAllow(item.sessionAllow);
  const scope = sessionAllow ? sessionAllowScope(sessionAllow, lang) : null;
  const allowLabel = sessionAllow ? t("approvalAllowOnce") : t("approvalAllow");

  const askSessionAllow = () => {
    if (!sessionAllow) return;
    const fallbackSession = [providerName(item.agent), folderName(item.cwd)].filter(Boolean).join(" · ");
    const prompt = buildSessionAllowConfirm(
      {
        allow: sessionAllow,
        lang,
        sessionTitle: sessionTitle?.trim() || fallbackSession || t("sessionsUntitled"),
        remoteHost: item.remoteHost,
        computerName: computerLabel?.trim() || computer?.trim() || t("settingsComputer"),
      },
      t,
    );
    confirmAction(prompt.title, prompt.body, { ok: prompt.ok, cancel: prompt.cancel }, () =>
      guard.tap(() => onDecide("allowSession", { sessionAllowId: sessionAllow.id })),
    );
  };

  return (
    <View ref={guard.viewRef} collapsable={false} onLayout={guard.onLayout} style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.top}>
        <Jellyfish mood="waiting" height={26} light={palette.scheme === "light"} still />
        <View style={styles.main}>
          <Text accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.tool, { color: palette.text }]}>
            {question ? t("approvalQuestion") : item.toolName}
          </Text>
          <View style={styles.metaRow}>
            <AgentLogo provider={item.agent} size={14} />
            <Text numberOfLines={3} maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.meta, { color: palette.textMuted }]}>
              {place}
            </Text>
          </View>
        </View>
        <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.time, { color: palette.subtle }]}>{ago(item.receivedAt)}</Text>
      </View>
      {question && parsedQuestions && item.canDecide ? (
        <QuestionForm
          item={item}
          questions={parsedQuestions}
          limit={CARD_LINES}
          busy={busy}
          disabled={disabled}
          onAnswer={(answers) => onDecide("answer", { answers })}
          onNoteFocus={onNoteFocus}
        />
      ) : question && readOnlyQuestionModel ? (
        <View style={[styles.code, { backgroundColor: palette.group }]}>
          <Text numberOfLines={whole ? undefined : 8} selectable style={[styles.questionText, { color: palette.text }]}>
            {readOnlyQuestionModel.fullText}
          </Text>
          {readOnlyQuestionModel.invisible ? <Text style={[styles.noticeBody, { color: palette.wait }]}>{t("approvalInvisible")}</Text> : null}
          {readOnlyQuestionModel.fullText.split("\n").length > 8 || readOnlyQuestionModel.fullText.length > 320 ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={whole ? t("sessionShowLess") : t("approvalShowAll")}
              hitSlop={8}
              onPress={() => {
                hapticTap();
                animateLayout(reduced);
                setWhole(!whole);
              }}
              style={styles.more}
            >
              <Text style={[styles.moreText, { color: palette.textMuted }]}>{whole ? t("sessionShowLess") : t("approvalShowAll")}</Text>
            </Pressable>
          ) : null}
        </View>
      ) : question ? (
        <View style={[styles.code, { backgroundColor: palette.group }]}>
          <Text numberOfLines={whole ? undefined : 8} selectable style={[styles.questionText, { color: palette.text }]}>
            {body}
          </Text>
          {long ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={whole ? t("sessionShowLess") : t("approvalShowAll")}
              hitSlop={8}
              onPress={() => {
                hapticTap();
                animateLayout(reduced);
                setWhole(!whole);
              }}
              style={styles.more}
            >
              <Text style={[styles.moreText, { color: palette.textMuted }]}>{whole ? t("sessionShowLess") : t("approvalShowAll")}</Text>
            </Pressable>
          ) : null}
        </View>
      ) : (
        <ApprovalBody view={view} />
      )}
      {question && parsedQuestions && item.canDecide ? null : question && !parsedQuestions ? (
        <View style={[styles.noticeBox, { backgroundColor: palette.group, borderColor: palette.border }]}>
          <Icon name="chat" size={16} color={palette.textMuted} />
          <Text style={[styles.noticeBody, { color: palette.textMuted }]}>{t("approvalQuestionBody")}</Text>
        </View>
      ) : !item.canDecide ? (
        <View style={[styles.noticeBox, { backgroundColor: palette.group, borderColor: palette.border }]}>
          <Icon name="lock" size={16} color={palette.wait} />
          <View style={styles.noticeCopy}>
            <Text style={[styles.noticeTitle, { color: palette.text }]}>{t("approvalReadOnlyTitle")}</Text>
            <Text style={[styles.noticeBody, { color: palette.textMuted }]}>{t("approvalReadOnlyBody")}</Text>
          </View>
        </View>
      ) : (
        <View style={rowStyle}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("a11yDenyTool", { tool })}
            disabled={held}
            onPress={() =>
              guard.tap(() => {
                hapticWarn();
                onDecide("deny");
              })
            }
            style={({ pressed }) => [buttonStyle, { backgroundColor: palette.fill, opacity: held ? 0.5 : pressed ? 0.8 : 1 }]}
          >
            <Icon name="close" size={17} color={palette.danger} />
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.danger }]}>{t("approvalDeny")}</Text>
          </Pressable>
          {view.gate === "computer" ? null : view.gate === "expand" ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("approvalExpandToAllow")}
              disabled={locked}
              onPress={() => {
                hapticTap();
                animateLayout(reduced);
                view.expand();
              }}
              style={({ pressed }) => [buttonStyle, { backgroundColor: palette.ink, opacity: locked ? 0.5 : pressed ? 0.85 : 1 }]}
            >
              <Icon name="down" size={17} color={palette.onInk} />
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalExpandToAllow")}</Text>
            </Pressable>
          ) : (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={sessionAllow ? `${allowLabel} ${tool}` : t("a11yAllowTool", { tool })}
              disabled={held}
              onPress={() =>
                guard.tap(() => {
                  hapticSuccess();
                  onDecide("allow");
                })
              }
              style={({ pressed }) => [buttonStyle, { backgroundColor: palette.ink, opacity: held ? 0.5 : pressed ? 0.85 : 1 }]}
            >
              {busy ? <ActivityIndicator color={palette.onInk} /> : <Icon name="check" size={17} color={palette.onInk} />}
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.onInk }]}>{allowLabel}</Text>
            </Pressable>
          )}
        </View>
      )}
      {sessionAllow && scope ? (
        <View style={[styles.sessionBox, singleColumn || scope.length > 48 ? styles.sessionBoxStack : null, { backgroundColor: palette.group, borderColor: palette.border }]}>
          <Text style={[singleColumn || scope.length > 48 ? null : styles.sessionScopeBeside, styles.sessionScope, { color: palette.textMuted }]}>{scope}</Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`${t("approvalAllowSession")} ${tool} · ${scope}`}
            disabled={held}
            onPress={askSessionAllow}
            style={[styles.sessionButton, { backgroundColor: palette.surface, borderColor: palette.border, opacity: held ? 0.5 : 1 }]}
          >
            <Icon name="shield" size={15} color={palette.text} />
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.sessionButtonText, { color: palette.text }]}>{t("approvalAllowSession")}</Text>
          </Pressable>
        </View>
      ) : null}
      {question || !item.canDecide ? null : reason === null ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("approvalDenyWithReason")}
          disabled={locked}
          hitSlop={6}
          onPress={() => {
            hapticTap();
            animateLayout(reduced);
            setReason("");
          }}
          style={styles.reasonLink}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.reasonLinkText, { color: palette.textMuted }]}>{t("approvalDenyWithReason")}</Text>
        </Pressable>
      ) : (
        <View style={styles.reasonBox}>
          <TextInput
            autoFocus
            multiline
            maxLength={2000}
            value={reason}
            onChangeText={setReason}
            onFocus={onNoteFocus}
            placeholder={t("approvalReasonPlaceholder")}
            placeholderTextColor={palette.subtle}
            style={[styles.reasonInput, { backgroundColor: palette.group, color: palette.text }]}
          />
          <View style={rowStyle}>
            <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} onPress={() => setReason(null)} style={[buttonStyle, { backgroundColor: palette.fill }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.text }]}>{t("cancel")}</Text>
            </Pressable>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("approvalDenySend")}
              disabled={locked || !trimmed}
              onPress={() => onDecide("deny", { message: trimmed })}
              style={[buttonStyle, { backgroundColor: palette.danger, opacity: locked || !trimmed ? 0.5 : 1 }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.onInk }]}>{t("approvalDenySend")}</Text>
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
  metaRow: { flexDirection: "row", alignItems: "center", gap: 5, marginTop: 2 },
  meta: { flex: 1, fontSize: 12.5 },
  time: { fontSize: 12 },
  code: { borderRadius: 14, paddingHorizontal: 12, paddingVertical: 10, gap: 6 },
  more: { alignSelf: "flex-start", minHeight: 44, justifyContent: "center" },
  moreText: { fontSize: 12.5, fontWeight: "700" },
  questionText: { fontSize: 15, lineHeight: 21 },
  noticeBox: { flexDirection: "row", alignItems: "flex-start", gap: 10, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingVertical: 10 },
  noticeCopy: { flex: 1, minWidth: 0, gap: 3 },
  noticeTitle: { fontSize: 13.5, lineHeight: 19, fontWeight: "700" },
  noticeBody: { flex: 1, fontSize: 13, lineHeight: 18 },
  row: { flexDirection: "row", gap: 10 },
  rowStack: { flexDirection: "column", alignItems: "stretch" },
  buttonStack: { flex: 0, width: "100%" },
  button: { flex: 1, minHeight: 46, paddingHorizontal: 12, paddingVertical: 10, borderRadius: 23, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6 },
  buttonText: { fontSize: 15, fontWeight: "700", flexShrink: 1, textAlign: "center" },
  sessionBox: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 10, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingVertical: 10 },
  sessionBoxStack: { flexDirection: "column", flexWrap: "nowrap", alignItems: "stretch" },
  sessionScope: { fontSize: 12.5, lineHeight: 18 },
  sessionScopeBeside: { flex: 1, minWidth: 160 },
  sessionButton: { minHeight: 44, paddingHorizontal: 14, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6 },
  sessionButtonText: { fontSize: 13.5, fontWeight: "700" },
  reasonLink: { alignSelf: "center", minHeight: 44, paddingHorizontal: 12, justifyContent: "center" },
  reasonLinkText: { fontSize: 13, fontWeight: "600" },
  reasonBox: { gap: 10 },
  reasonInput: { minHeight: 64, maxHeight: 140, borderRadius: 14, paddingHorizontal: 12, paddingTop: 10, paddingBottom: 10, fontSize: 15, textAlignVertical: "top" },
});
