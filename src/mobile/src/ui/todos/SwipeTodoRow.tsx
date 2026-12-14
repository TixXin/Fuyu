import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Animated, PanResponder, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";

const ACTION_WIDTH = 78;

type Props = {
  title: string;
  meta: string | null;
  completed: boolean;
  planned: boolean;
  active: boolean;
  canToggle: boolean;
  canDelete: boolean;
  palette: Palette;
  onToggle?: () => void;
  onRemove?: () => void;
};

export function SwipeTodoRow({ title, meta, completed, planned, active, canToggle, canDelete, palette, onToggle, onRemove }: Props) {
  const t = useText();
  const reduced = useReducedMotion();
  const translateX = useRef(new Animated.Value(0)).current;
  const offset = useRef(0);
  const [open, setOpen] = useState(false);

  const snap = useCallback(
    (to: number) => {
      offset.current = to;
      setOpen(to < 0);
      if (reduced) {
        translateX.setValue(to);
        return;
      }
      Animated.timing(translateX, { toValue: to, duration: 160, useNativeDriver: true }).start();
    },
    [reduced, translateX],
  );

  useEffect(() => {
    if (!canDelete && offset.current !== 0) snap(0);
  }, [canDelete, snap]);

  const responder = useMemo(
    () =>
      PanResponder.create({
        onMoveShouldSetPanResponder: (_event, gesture) => canDelete && Math.abs(gesture.dx) > 12 && Math.abs(gesture.dx) > Math.abs(gesture.dy) * 1.5,
        onPanResponderMove: (_event, gesture) => {
          const next = Math.max(-ACTION_WIDTH, Math.min(0, offset.current + gesture.dx));
          translateX.setValue(next);
        },
        onPanResponderRelease: (_event, gesture) => {
          const next = offset.current + gesture.dx;
          snap(next < -ACTION_WIDTH * 0.4 || gesture.vx < -0.35 ? -ACTION_WIDTH : 0);
        },
        onPanResponderTerminate: () => snap(offset.current),
      }),
    [canDelete, snap, translateX],
  );

  const pressRow = () => {
    if (open) {
      snap(0);
      return;
    }
    if (canToggle) onToggle?.();
  };

  const triggerDelete = () => {
    snap(0);
    onRemove?.();
  };

  return (
    <View style={styles.wrap}>
      {canDelete ? (
        <View style={[styles.behind, { backgroundColor: palette.danger }]}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`${t("todosDeleteAction")} ${title}`}
            onPress={triggerDelete}
            style={styles.deleteButton}
          >
            <Icon name="trash" size={16} color="#ffffff" />
            <Text style={styles.deleteText}>{t("todosDeleteAction")}</Text>
          </Pressable>
        </View>
      ) : null}
      <Animated.View style={[styles.slide, { backgroundColor: palette.background, transform: [{ translateX }] }]} {...(canDelete ? responder.panHandlers : {})}>
        <Pressable
          accessibilityRole={canToggle ? "checkbox" : "text"}
          accessibilityLabel={meta ? `${title}, ${meta}` : title}
          accessibilityState={canToggle ? { checked: completed } : undefined}
          disabled={!canToggle && !open}
          onPress={pressRow}
          onLongPress={canDelete ? onRemove : undefined}
          style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}
        >
          <View
            style={[
              styles.box,
              planned
                ? [styles.planned, { borderColor: palette.subtle }]
                : completed
                  ? { backgroundColor: palette.success, borderColor: palette.success }
                  : { borderColor: palette.subtle },
            ]}
          >
            {completed ? <Icon name="check" size={14} color="#ffffff" /> : null}
          </View>
          <View style={styles.main}>
            <Text style={[styles.title, { color: completed ? palette.subtle : palette.text }, completed ? styles.done : null]}>{title}</Text>
            {meta ? <Text style={[styles.meta, { color: palette.textMuted }]}>{meta}</Text> : null}
          </View>
          {active ? <View style={[styles.active, { backgroundColor: palette.run }]} /> : null}
        </Pressable>
      </Animated.View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { position: "relative", borderRadius: 18, overflow: "hidden" },
  behind: { position: "absolute", top: 0, bottom: 0, right: 0, width: ACTION_WIDTH + 16, alignItems: "flex-end", justifyContent: "center" },
  deleteButton: { width: ACTION_WIDTH, height: "100%", minHeight: 48, alignItems: "center", justifyContent: "center", gap: 2 },
  deleteText: { color: "#ffffff", fontSize: 12, fontWeight: "700" },
  slide: { borderRadius: 18 },
  row: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 52, paddingHorizontal: 14, paddingVertical: 14, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  box: { width: 22, height: 22, borderRadius: 7, borderWidth: 1.5, alignItems: "center", justifyContent: "center" },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, lineHeight: 21 },
  done: { textDecorationLine: "line-through" },
  meta: { fontSize: 12, marginTop: 2 },
  planned: { borderStyle: "dashed", borderRadius: 11 },
  active: { width: 8, height: 8, borderRadius: 4 },
});
