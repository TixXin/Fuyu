import { useCallback, useEffect, useRef, useState, type ComponentRef } from "react";
import { Keyboard, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { ApprovalCard } from "../approvals/ApprovalCard.tsx";
import { ShiftWatch } from "../approvals/ShiftWatch.tsx";
import { announceContent } from "../approvals/shiftClock.ts";
import { useWindowShift } from "../approvals/useWindowShift.ts";
import type { ApprovalDecisionChoice, DecideOptions } from "../approvals/sessionAllow.ts";
import type { TaggedApproval } from "../approvals/taggedApprovals.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import { computePinnedTrayMaxHeight, hasArrivedApproval, PINNED_BAR_HEIGHT, revealOffset } from "./pinnedApprovals.ts";

type Props = {
  sessionKey: string;
  items: readonly TaggedApproval[];
  computerLabel: string;
  sessionTitle: string;
  deciding: ReadonlySet<string>;
  online: boolean;
  bodyHeight: number;
  onDecide: (item: TaggedApproval, decision: ApprovalDecisionChoice, options?: DecideOptions) => void;
};

export function PinnedApprovalsTray({
  sessionKey,
  items,
  computerLabel,
  sessionTitle,
  deciding,
  online,
  bodyHeight,
  onDecide,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const reducedMotion = useReducedMotion();
  const scrollRef = useRef<ComponentRef<typeof ScrollView>>(null);
  const wrapRef = useRef<ComponentRef<typeof View>>(null);
  const measureWindow = useWindowShift(wrapRef);
  const viewportHeight = useRef(0);
  const cardBoxes = useRef(new Map<string, { y: number; height: number }>());
  const [noteKey, setNoteKey] = useState<string | null>(null);
  const prevKeys = useRef<readonly string[]>([]);
  const [expanded, setExpanded] = useState(true);
  const [keyboardOpen, setKeyboardOpen] = useState(false);

  useEffect(() => {
    prevKeys.current = [];
    setExpanded(true);
  }, [sessionKey]);

  const keysSignature = items.map((item) => item.key).join("\u0000");
  useEffect(() => {
    const nextKeys = items.map((item) => item.key);
    if (hasArrivedApproval(prevKeys.current, nextKeys)) setExpanded(true);
    prevKeys.current = nextKeys;
  }, [keysSignature, items]);

  useEffect(() => {
    const show = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillShow" : "keyboardDidShow", () => setKeyboardOpen(true));
    const hide = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillHide" : "keyboardDidHide", () => {
      setKeyboardOpen(false);
      setNoteKey(null);
    });
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);

  const editing = keyboardOpen && noteKey !== null;
  const reveal = useCallback(() => {
    const box = editing && noteKey ? cardBoxes.current.get(noteKey) : undefined;
    if (!box || viewportHeight.current <= 0) return;
    const y = revealOffset(box, viewportHeight.current);
    requestAnimationFrame(() => scrollRef.current?.scrollTo({ y, animated: !reducedMotion }));
  }, [editing, noteKey, reducedMotion]);
  useEffect(reveal, [reveal]);

  if (items.length === 0) return null;

  const maxHeight = computePinnedTrayMaxHeight({ bodyHeight, keyboardOpen, expanded, editing });
  const toggleLabel = expanded ? t("sessionApprovalsCollapse") : t("sessionApprovalsExpand");
  const pendingLabel = t("sessionsPending", { count: items.length });

  return (
    <View ref={wrapRef} onLayout={measureWindow} style={[styles.wrap, { backgroundColor: palette.background, borderTopColor: palette.border }]}>
      <ShiftWatch keys={items.map((item) => item.key)} extra={`${expanded}:${bodyHeight}:${keyboardOpen}`} />
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded }}
        accessibilityLabel={`${pendingLabel} · ${toggleLabel}`}
        onPress={() => setExpanded((open) => !open)}
        style={({ pressed }) => [styles.bar, { backgroundColor: pressed ? palette.fill : palette.surface }]}
      >
        <Jellyfish mood="waiting" height={20} light={palette.scheme === "light"} still />
        <View style={styles.barText}>
          <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.count, { color: palette.text }]}>
            {pendingLabel}
          </Text>
          {!expanded ? (
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.hint, { color: palette.textMuted }]}>
              {t("sessionApprovalsTapToView")}
            </Text>
          ) : null}
        </View>
        <View style={styles.toggle}>
          <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.toggleText, { color: palette.accent }]}>
            {toggleLabel}
          </Text>
          <View style={expanded ? undefined : styles.chevronUp}>
            <Icon name="down" size={16} color={palette.accent} />
          </View>
        </View>
      </Pressable>
      {expanded ? (
        <ScrollView
          ref={scrollRef}
          style={{ maxHeight }}
          contentContainerStyle={styles.cards}
          keyboardShouldPersistTaps="handled"
          nestedScrollEnabled
          onLayout={(event) => {
            viewportHeight.current = event.nativeEvent.layout.height;
            reveal();
          }}
          onContentSizeChange={() => {
            announceContent();
            reveal();
          }}
        >
          {items.map((item) => (
            <View
              key={item.key}
              onLayout={(event) => {
                const { y, height } = event.nativeEvent.layout;
                cardBoxes.current.set(item.key, { y, height });
                reveal();
              }}
            >
              <ApprovalCard
                item={item}
                computerLabel={computerLabel}
                sessionTitle={sessionTitle}
                busy={deciding.has(item.key)}
                disabled={!online}
                onDecide={(decision, options) => onDecide(item, decision, options)}
                onNoteFocus={() => setNoteKey(item.key)}
              />
            </View>
          ))}
        </ScrollView>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth },
  bar: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: PINNED_BAR_HEIGHT, paddingHorizontal: 14, paddingVertical: 8 },
  barText: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  count: { fontSize: 14, fontWeight: "700" },
  hint: { fontSize: 12.5 },
  toggle: { flexDirection: "row", alignItems: "center", gap: 4, flexShrink: 0 },
  toggleText: { fontSize: 13, fontWeight: "600" },
  chevronUp: { transform: [{ rotate: "180deg" }] },
  cards: { paddingHorizontal: 14, paddingTop: 8, paddingBottom: 12, gap: 10 },
});
