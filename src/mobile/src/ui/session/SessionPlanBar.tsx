import { useCallback, useEffect, useMemo, useRef, useState, type ComponentRef } from "react";
import { Keyboard, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { animateLayout } from "../motion.ts";
import { PulseDot } from "../PulseDot.tsx";
import { announcePolite } from "../useStatusAnnouncements.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import type { Message } from "./MessageView.tsx";
import { cleanTranscriptMessages } from "./messageClean.ts";
import { pairTools } from "./pairTools.ts";
import { derivePlan } from "./planDerive.ts";
import { PlanRowMark } from "./PlanRowMark.tsx";
import { planSummary, spokenStep } from "./planSummary.ts";
import { planView, type PlanView } from "./planView.ts";
import type { EarlierFooterState } from "./sessionControl.ts";

export type PlanSource = {
  messages: Message[] | null;
  working: boolean;
  earlier: EarlierFooterState;
  onLoadEarlier: () => void;
};

type Props = PlanSource & { sessionKey: string; bodyHeight: number; compact: boolean };

const BAR_MIN = 44;

function useKeyboardOpen(): boolean {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const show = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillShow" : "keyboardDidShow", () => setOpen(true));
    const hide = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillHide" : "keyboardDidHide", () => setOpen(false));
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);
  return open;
}

export function SessionPlanBar({ messages, working, earlier, onLoadEarlier, sessionKey, bodyHeight, compact }: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const keyboardOpen = useKeyboardOpen();
  const [open, setOpen] = useState(false);
  const scrollRef = useRef<ComponentRef<typeof ScrollView>>(null);
  const revealed = useRef(false);
  const lastMode = useRef<PlanView["mode"] | null>(null);
  const wasVisible = useRef(false);

  const plan = useMemo(() => derivePlan(pairTools(cleanTranscriptMessages(messages ?? []))), [messages]);
  const view = planView(plan, working);

  useEffect(() => {
    setOpen(false);
    lastMode.current = null;
  }, [sessionKey]);

  useEffect(() => {
    const mode = view?.mode ?? null;
    if (mode === "done" && lastMode.current !== null && lastMode.current !== "done" && view) announcePolite(t("planAnnounceDone", { total: view.total }));
    lastMode.current = mode;
  }, [view, t]);

  if (Boolean(view) !== wasVisible.current) {
    wasVisible.current = Boolean(view);
    animateLayout(reduced);
  }

  const toggle = useCallback(() => {
    animateLayout(reduced);
    revealed.current = false;
    setOpen((value) => !value);
  }, [reduced]);

  if (!view) return null;
  const expanded = open && !compact && !keyboardOpen;
  const summary = planSummary(view, t);
  const hint = t(expanded ? "planCollapseHint" : "planExpandHint");
  const markColor = view.mode === "done" ? palette.success : view.mode === "running" ? palette.run : palette.textMuted;
  const maxHeight = Math.max(120, Math.min(bodyHeight * 0.4, 320));
  const needsEarlier = view.partial || view.uncertain;

  return (
    <View style={[styles.wrap, { backgroundColor: palette.background, borderTopColor: palette.border }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded }}
        accessibilityLabel={t("planA11yBar", { summary, hint })}
        onPress={toggle}
        disabled={compact || keyboardOpen}
        style={({ pressed }) => [styles.bar, { backgroundColor: pressed ? palette.fill : palette.surface }]}
      >
        <View style={styles.mark}>
          {view.mode === "done" ? <Icon name="check" size={16} color={markColor} /> : view.mode === "running" ? <PulseDot color={markColor} size={8} active /> : <Icon name="pause" size={14} color={markColor} />}
        </View>
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.summary, { color: palette.text }]}>
          {summary}
        </Text>
        {!compact && !keyboardOpen ? <View style={expanded ? styles.chevronUp : undefined}><Icon name="down" size={16} color={palette.accent} /></View> : null}
      </Pressable>
      {expanded ? (
        <ScrollView ref={scrollRef} style={{ maxHeight }} contentContainerStyle={styles.body} nestedScrollEnabled keyboardShouldPersistTaps="handled">
          {view.intro ? <Text style={[styles.intro, { color: palette.textMuted }]}>{view.intro}</Text> : null}
          {view.known ? (
            view.rows.map((row, index) => (
              <View
                key={index}
                accessible
                accessibilityLabel={spokenStep(row.status, row.text, index, t)}
                style={styles.row}
                onLayout={(event) => {
                  if (row.status !== "active" || revealed.current) return;
                  revealed.current = true;
                  scrollRef.current?.scrollTo({ y: Math.max(0, event.nativeEvent.layout.y - 8), animated: false });
                }}
              >
                <PlanRowMark status={row.status} palette={palette} />
                <Text numberOfLines={3} style={[styles.rowText, { color: row.status === "todo" || row.status === "done" || row.status === "skipped" ? palette.textMuted : palette.text }, row.status === "active" && styles.activeText]}>
                  {row.text || t("planStepN", { n: index + 1 })}
                </Text>
              </View>
            ))
          ) : (
            <Text style={[styles.note, { color: palette.textMuted }]}>{t("planPartial")}</Text>
          )}
          {view.hiddenRows > 0 ? <Text style={[styles.note, { color: palette.textMuted }]}>{t("planMore", { count: view.hiddenRows })}</Text> : null}
          {view.uncertain && view.known ? <Text style={[styles.note, { color: palette.textMuted }]}>{t(earlier === "button" ? "planUncertainLoad" : "planUncertain")}</Text> : null}
          {needsEarlier && (earlier === "button" || earlier === "loading") ? (
            <Pressable accessibilityRole="button" accessibilityLabel={t("planLoadEarlierA11y")} disabled={earlier === "loading"} onPress={onLoadEarlier} style={styles.load}>
              <Text style={[styles.loadText, { color: palette.accent }]}>{t(earlier === "loading" ? "planLoadingEarlier" : "planLoadEarlier")}</Text>
            </Pressable>
          ) : null}
          {needsEarlier && earlier === "old-desktop" ? <Text style={[styles.note, { color: palette.textMuted }]}>{t("planOldDesktop")}</Text> : null}
        </ScrollView>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth },
  bar: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: BAR_MIN, paddingHorizontal: 14, paddingVertical: 8 },
  mark: { width: 18, alignItems: "center", justifyContent: "center" },
  summary: { flex: 1, minWidth: 0, fontSize: 14, fontWeight: "600", fontVariant: ["tabular-nums"] },
  chevronUp: { transform: [{ rotate: "180deg" }] },
  body: { paddingHorizontal: 14, paddingTop: 4, paddingBottom: 10, gap: 8 },
  intro: { fontSize: 12.5, lineHeight: 18 },
  row: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  rowText: { flex: 1, minWidth: 0, fontSize: 14, lineHeight: 20 },
  activeText: { fontWeight: "700" },
  note: { fontSize: 12.5, lineHeight: 18 },
  load: { minHeight: 44, alignItems: "flex-start", justifyContent: "center" },
  loadText: { fontSize: 14, lineHeight: 20, fontWeight: "600" },
});
