import { useEffect, useMemo, useState } from "react";
import {
  ActivityIndicator,
  Pressable,
  StyleSheet,
  Text,
  TextInput,
  useWindowDimensions,
  View,
  type LayoutChangeEvent,
  type TextLayoutEvent,
} from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticSuccess, hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { animateLayout } from "../motion.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { approvalTapKey, estimateLines, fits, hiddenLines } from "./approvalGate.ts";
import { approvalIdentity } from "./useApprovalView.ts";
import { useTapGuard } from "./useTapGuard.ts";
import {
  answeredQuestionCount,
  buildQuestionAnswers,
  buildQuestionViewModel,
  EMPTY_QUESTION_PICK,
  questionGate,
  setQuestionCustomText,
  toggleQuestionOption,
  type ApprovalQuestion,
  type QuestionAnswers,
  type QuestionPick,
} from "./questionModel.ts";

const MEASURE_FONT = 14.5;
const MEASURE_LINE = 20;
const BOX_INSET = 12;

type QuestionItemIdentity = {
  id: number;
  agent: string;
  sessionId: string;
  receivedAt: number;
  toolInput: unknown;
};

type Props = {
  item: QuestionItemIdentity;
  questions: ApprovalQuestion[];
  limit: number;
  inline?: boolean;
  busy: boolean;
  disabled: boolean;
  onAnswer: (answers: QuestionAnswers) => void;
  onNoteFocus?: () => void;
};

export function QuestionForm({ item, questions, limit, inline = false, busy, disabled, onAnswer, onNoteFocus }: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const { fontScale } = useWindowDimensions();
  const identity = approvalIdentity(item);
  const model = useMemo(() => buildQuestionViewModel(questions, { toolInput: item.toolInput, item }), [questions, item]);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [width, setWidth] = useState(0);
  const [measured, setMeasured] = useState<{ text: string; lines: number } | null>(null);
  const [picks, setPicks] = useState<QuestionPick[]>([]);

  useEffect(() => {
    setPicks([]);
  }, [identity]);

  const lines = measured && measured.text === model.fullText ? measured.lines : null;
  const estimated = estimateLines(model.fullText, width, MEASURE_FONT, fontScale);
  const fit = fits(limit, lines, estimated);
  const expanded = expandedId === identity;
  const gate = questionGate(model, { expanded, fit });
  const hidden = hiddenLines(limit, lines, estimated, model.fullText);
  const tapKey = approvalTapKey(identity, expanded, model.fullText);
  const guard = useTapGuard(tapKey, busy);
  const locked = busy || disabled;
  const held = locked || !guard.ready;

  const answers = useMemo(() => buildQuestionAnswers(questions, picks), [questions, picks]);
  const doneCount = useMemo(() => answeredQuestionCount(questions, picks), [questions, picks]);

  const onBoxLayout = (event: LayoutChangeEvent) => {
    const next = Math.max(0, Math.floor(event.nativeEvent.layout.width - BOX_INSET * 2));
    setWidth((current) => (current === next ? current : next));
  };

  const onMeasureLayout = (event: TextLayoutEvent) => {
    const count = event.nativeEvent.lines.length;
    setMeasured((current) => (current && current.text === model.fullText && current.lines === count ? current : { text: model.fullText, lines: count }));
  };

  const updatePick = (index: number, change: (current: QuestionPick) => QuestionPick) => {
    setPicks((current) =>
      questions.map((_, at) => (at === index ? change(current[at] ?? EMPTY_QUESTION_PICK) : current[at] ?? EMPTY_QUESTION_PICK)),
    );
  };

  const expand = () => {
    hapticTap();
    animateLayout(reduced);
    setExpandedId(identity);
  };

  const submitLabel =
    answers || questions.length <= 1
      ? t("questionSubmit")
      : t("questionSubmitProgress", { done: doneCount, total: questions.length });

  return (
    <View style={styles.root} onLayout={onBoxLayout}>
      <Text
        accessibilityElementsHidden
        importantForAccessibility="no-hide-descendants"
        pointerEvents="none"
        onTextLayout={onMeasureLayout}
        style={styles.measure}
      >
        {model.fullText}
      </Text>
      {gate !== "approve" ? (
        <View style={[styles.previewBox, { backgroundColor: palette.group }]}>
          <View style={[styles.clip, { maxHeight: limit * MEASURE_LINE }]}>
            <Text selectable style={[styles.previewText, { color: palette.text }]}>
              {model.fullText}
            </Text>
          </View>
          {model.invisible ? <Text style={[styles.note, { color: palette.wait }]}>{t("approvalInvisible")}</Text> : null}
          {model.truncated ? <Text style={[styles.note, { color: palette.danger }]}>{t("approvalTruncated")}</Text> : null}
          {gate === "expand" && hidden > 0 ? (
            <Text style={[styles.moreHint, { color: palette.textMuted }]}>{t("approvalMoreLines", { n: hidden })}</Text>
          ) : null}
          {gate === "expand" ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("questionExpandToAnswer")}
              disabled={locked}
              onPress={expand}
              style={({ pressed }) => [
                styles.primaryButton,
                { backgroundColor: palette.ink, opacity: locked ? 0.5 : pressed ? 0.85 : 1 },
              ]}
            >
              <Icon name="down" size={16} color={palette.onInk} />
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.primaryText, { color: palette.onInk }]}>
                {t("questionExpandToAnswer")}
              </Text>
            </Pressable>
          ) : null}
        </View>
      ) : (
        <View style={styles.form}>
          {model.invisible ? (
            <View style={[styles.warnBox, { backgroundColor: palette.group, borderColor: palette.wait }]}>
              <Text style={[styles.note, { color: palette.wait }]}>{t("approvalInvisible")}</Text>
            </View>
          ) : null}
          {model.questions.map((entry, index) => {
            const current = picks[index] ?? EMPTY_QUESTION_PICK;
            const rawQuestion = questions[index];
            return (
              <View
                key={entry.rawQuestion}
                style={[styles.questionBlock, inline ? styles.questionBlockInline : null, { backgroundColor: palette.group }]}
              >
                {entry.header || model.questions.length > 1 || entry.multiSelect ? (
                  <View style={styles.headRow}>
                    {model.questions.length > 1 ? (
                      <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.stepTag, { color: palette.textMuted }]}>
                        {t("questionStep", { n: index + 1, total: model.questions.length })}
                      </Text>
                    ) : null}
                    {entry.header ? (
                      <Text style={[styles.headerBadge, { backgroundColor: palette.surface, color: palette.text, borderColor: palette.border }]}>
                        {entry.header}
                      </Text>
                    ) : null}
                    {entry.multiSelect ? (
                      <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.multiTag, { color: palette.textMuted }]}>
                        {t("questionMultiHint")}
                      </Text>
                    ) : null}
                  </View>
                ) : null}
                <Text selectable style={[styles.questionText, { color: palette.text }]}>
                  {entry.question}
                </Text>
                {entry.options.length > 0 ? (
                  <View style={styles.options} accessibilityRole={entry.multiSelect ? undefined : "radiogroup"}>
                    {entry.options.map((opt) => {
                      const chosen = current.labels.includes(opt.rawLabel);
                      const a11y = opt.description ? `${opt.label}，${opt.description}` : opt.label;
                      return (
                        <Pressable
                          key={opt.rawLabel}
                          accessibilityRole={entry.multiSelect ? "checkbox" : "radio"}
                          accessibilityState={{ checked: chosen, disabled: locked }}
                          accessibilityLabel={a11y}
                          disabled={locked}
                          onPress={() => {
                            hapticTap();
                            updatePick(index, (prev) => toggleQuestionOption(prev, rawQuestion, opt.rawLabel));
                          }}
                          style={({ pressed }) => [
                            styles.option,
                            {
                              backgroundColor: chosen ? palette.fill : palette.surface,
                              borderColor: chosen ? palette.ink : palette.border,
                              opacity: locked ? 0.5 : pressed ? 0.82 : 1,
                            },
                          ]}
                        >
                          <View
                            style={[
                              styles.indicator,
                              entry.multiSelect ? styles.checkbox : styles.radio,
                              {
                                backgroundColor: chosen ? palette.ink : palette.surface,
                                borderColor: chosen ? palette.ink : palette.subtle,
                              },
                            ]}
                          >
                            {chosen ? <Icon name="check" size={12} color={palette.onInk} /> : null}
                          </View>
                          <View style={styles.optionCopy}>
                            <Text style={[styles.optionLabel, { color: palette.text }]}>{opt.label}</Text>
                            {opt.description ? (
                              <Text style={[styles.optionDesc, { color: palette.textMuted }]}>{opt.description}</Text>
                            ) : null}
                          </View>
                        </Pressable>
                      );
                    })}
                  </View>
                ) : null}
                {entry.allowCustom ? (
                  <TextInput
                    editable={!locked}
                    maxLength={2000}
                    value={current.text}
                    onChangeText={(value) => updatePick(index, () => setQuestionCustomText(rawQuestion, value))}
                    onFocus={onNoteFocus}
                    placeholder={entry.options.length > 0 ? t("questionCustomPlaceholder") : t("questionCustomOnlyPlaceholder")}
                    placeholderTextColor={palette.subtle}
                    accessibilityLabel={`${entry.question} · ${t("questionCustomLabel")}`}
                    returnKeyType="done"
                    style={[
                      styles.customInput,
                      {
                        backgroundColor: palette.surface,
                        color: palette.text,
                        borderColor: current.text.trim() ? palette.ink : palette.border,
                      },
                    ]}
                  />
                ) : null}
              </View>
            );
          })}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("a11yQuestionSubmit")}
            accessibilityState={{ disabled: held || !answers, busy }}
            disabled={held || !answers}
            onPress={() => {
              if (!answers) return;
              guard.tap(() => {
                hapticSuccess();
                onAnswer(answers);
              });
            }}
            style={({ pressed }) => [
              styles.primaryButton,
              { backgroundColor: palette.ink, opacity: held || !answers ? 0.45 : pressed ? 0.85 : 1 },
            ]}
          >
            {busy ? <ActivityIndicator color={palette.onInk} /> : <Icon name="send" size={16} color={palette.onInk} />}
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.primaryText, { color: palette.onInk }]}>
              {submitLabel}
            </Text>
          </Pressable>
        </View>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  root: { position: "relative" },
  measure: {
    position: "absolute",
    opacity: 0,
    left: 0,
    right: 0,
    fontSize: MEASURE_FONT,
    lineHeight: MEASURE_LINE,
    paddingHorizontal: BOX_INSET,
  },
  previewBox: { borderRadius: 14, paddingHorizontal: BOX_INSET, paddingVertical: 10, gap: 8 },
  clip: { overflow: "hidden" },
  previewText: { fontSize: MEASURE_FONT, lineHeight: MEASURE_LINE },
  moreHint: { fontSize: 12.5, lineHeight: 17 },
  warnBox: { borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 10, paddingVertical: 8 },
  note: { fontSize: 12.5, lineHeight: 17, fontWeight: "600" },
  form: { gap: 10 },
  questionBlock: { borderRadius: 14, paddingHorizontal: BOX_INSET, paddingVertical: 10, gap: 8 },
  questionBlockInline: { paddingVertical: 9 },
  headRow: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6 },
  stepTag: { fontSize: 12, fontWeight: "700" },
  headerBadge: {
    fontSize: 12,
    fontWeight: "700",
    paddingHorizontal: 8,
    paddingVertical: 2,
    borderRadius: 8,
    borderWidth: StyleSheet.hairlineWidth,
    overflow: "hidden",
  },
  multiTag: { fontSize: 12, fontWeight: "600" },
  questionText: { fontSize: 15, lineHeight: 21, fontWeight: "600" },
  options: { gap: 8 },
  option: {
    minHeight: 44,
    borderRadius: 12,
    borderWidth: 1.5,
    paddingHorizontal: 12,
    paddingVertical: 10,
    flexDirection: "row",
    alignItems: "flex-start",
    gap: 10,
  },
  indicator: {
    width: 20,
    height: 20,
    marginTop: 1,
    borderWidth: 1.5,
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
  radio: { borderRadius: 10 },
  checkbox: { borderRadius: 6 },
  optionCopy: { flex: 1, minWidth: 0, gap: 2 },
  optionLabel: { fontSize: 14.5, lineHeight: 20, fontWeight: "600" },
  optionDesc: { fontSize: 13, lineHeight: 18 },
  customInput: {
    minHeight: 44,
    borderRadius: 12,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 12,
    paddingVertical: 10,
    fontSize: 14.5,
  },
  primaryButton: {
    minHeight: 46,
    paddingHorizontal: 16,
    paddingVertical: 10,
    borderRadius: 23,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 6,
  },
  primaryText: { fontSize: 15, fontWeight: "700", flexShrink: 1, textAlign: "center" },
});
