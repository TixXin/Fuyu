import { router } from "expo-router";
import { useState } from "react";
import { Alert, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import {
  QUICK_REPLY_MAX_COUNT,
  QUICK_REPLY_MAX_LENGTH,
  type QuickReplyItem,
  type QuickReplyMutationError,
} from "../src/core/quickReplies.ts";
import { useQuickReplies } from "../src/core/quickRepliesStore.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import { font, radius, space } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { FONT_SCALE_CONTROL } from "../src/ui/fontScale.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { InputSheet } from "../src/ui/InputSheet.tsx";
import { useLayoutMetrics } from "../src/ui/layout.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { useFocusTarget } from "../src/ui/useModalFocus.ts";

export default function QuickRepliesScreen() {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const layout = useLayoutMetrics();
  const { items, isCustomized, add, update, remove, move, reset } = useQuickReplies(lang);
  const [editing, setEditing] = useState<QuickReplyItem | null>(null);
  const [adding, setAdding] = useState(false);
  const [sheetError, setSheetError] = useState<string | null>(null);
  const addTriggerRef = useFocusTarget();

  const atLimit = items.length >= QUICK_REPLY_MAX_COUNT;

  const errorTextOf = (reason: QuickReplyMutationError): string => {
    if (reason === "too-long") return t("quickReplyErrTooLong", { max: QUICK_REPLY_MAX_LENGTH });
    if (reason === "limit") return t("quickReplyLimitHint", { max: QUICK_REPLY_MAX_COUNT });
    return t("quickReplyErrEmpty");
  };

  const openAdd = () => {
    setSheetError(null);
    setAdding(true);
  };

  const openEdit = (item: QuickReplyItem) => {
    setSheetError(null);
    setEditing(item);
  };

  const closeSheet = () => {
    setAdding(false);
    setEditing(null);
    setSheetError(null);
  };

  const submitSheet = (value: string) => {
    const result = editing ? update(editing.id, value) : add(value);
    if (!result.ok) {
      setSheetError(errorTextOf(result.reason));
      return;
    }
    hapticTap();
    closeSheet();
  };

  const confirmReset = () => {
    Alert.alert(t("quickReplyResetTitle"), t("quickReplyResetBody"), [
      { text: t("cancel"), style: "cancel" },
      {
        text: t("quickReplyResetConfirm"),
        style: "destructive",
        onPress: () => {
          hapticTap();
          reset();
        },
      },
    ]);
  };

  return (
    <Screen title={t("quickReplyTitle")} onBack={() => router.back()}>
      <ScrollView contentContainerStyle={styles.content} showsVerticalScrollIndicator={false}>
        <Text style={[styles.hint, { color: palette.textMuted }]}>{t("quickReplyPageHint")}</Text>

        {items.length === 0 ? (
          <View style={[styles.emptyCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Text style={[styles.emptyTitle, { color: palette.text }]}>{t("quickReplyEmptyTitle")}</Text>
            <Text style={[styles.emptyBody, { color: palette.textMuted }]}>{t("quickReplyEmptyBody")}</Text>
          </View>
        ) : (
          <View style={styles.list}>
            {items.map((item, index) => (
              <View
                key={item.id}
                style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}
              >
                <Text style={[styles.itemText, { color: palette.text }]}>{item.text}</Text>
                <View style={[styles.actions, layout.singleColumn ? styles.actionsWrap : null]}>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t("quickReplyMoveUp", { text: item.text })}
                    accessibilityState={{ disabled: index === 0 }}
                    disabled={index === 0}
                    onPress={() => {
                      hapticTap();
                      move(item.id, "up");
                    }}
                    style={({ pressed }) => [
                      styles.iconBtn,
                      { backgroundColor: palette.fill, opacity: index === 0 ? 0.35 : pressed ? 0.72 : 1 },
                    ]}
                  >
                    <Icon name="up" size={18} color={palette.text} />
                  </Pressable>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t("quickReplyMoveDown", { text: item.text })}
                    accessibilityState={{ disabled: index === items.length - 1 }}
                    disabled={index === items.length - 1}
                    onPress={() => {
                      hapticTap();
                      move(item.id, "down");
                    }}
                    style={({ pressed }) => [
                      styles.iconBtn,
                      { backgroundColor: palette.fill, opacity: index === items.length - 1 ? 0.35 : pressed ? 0.72 : 1 },
                    ]}
                  >
                    <Icon name="down" size={18} color={palette.text} />
                  </Pressable>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t("quickReplyEditItem", { text: item.text })}
                    onPress={() => openEdit(item)}
                    style={({ pressed }) => [
                      styles.iconBtn,
                      { backgroundColor: palette.fill, opacity: pressed ? 0.72 : 1 },
                    ]}
                  >
                    <Icon name="edit" size={17} color={palette.text} />
                  </Pressable>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t("quickReplyDeleteItem", { text: item.text })}
                    onPress={() => {
                      hapticTap();
                      remove(item.id);
                    }}
                    style={({ pressed }) => [
                      styles.iconBtn,
                      { backgroundColor: palette.fill, opacity: pressed ? 0.72 : 1 },
                    ]}
                  >
                    <Icon name="trash" size={17} color={palette.danger} />
                  </Pressable>
                </View>
              </View>
            ))}
          </View>
        )}

        {atLimit ? (
          <Text style={[styles.limitHint, { color: palette.textMuted }]}>
            {t("quickReplyLimitHint", { max: QUICK_REPLY_MAX_COUNT })}
          </Text>
        ) : null}

        <View style={styles.footer}>
          <Pressable
            ref={addTriggerRef}
            accessibilityRole="button"
            accessibilityLabel={t("quickReplyAdd")}
            accessibilityState={{ disabled: atLimit }}
            disabled={atLimit}
            onPress={openAdd}
            style={({ pressed }) => [
              styles.primaryBtn,
              { backgroundColor: palette.ink, opacity: atLimit ? 0.4 : pressed ? 0.8 : 1 },
            ]}
          >
            <Icon name="plus" size={18} color={palette.onInk} />
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.primaryText, { color: palette.onInk }]}>
              {t("quickReplyAdd")}
            </Text>
          </Pressable>

          {isCustomized ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("quickReplyReset")}
              onPress={confirmReset}
              style={({ pressed }) => [
                styles.secondaryBtn,
                { backgroundColor: palette.surface, borderColor: palette.border, opacity: pressed ? 0.72 : 1 },
              ]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.secondaryText, { color: palette.text }]}>
                {t("quickReplyReset")}
              </Text>
            </Pressable>
          ) : null}
        </View>
      </ScrollView>

      <InputSheet
        visible={adding || editing !== null}
        title={editing ? t("quickReplyEditTitle") : t("quickReplyAddTitle")}
        hint={editing ? t("quickReplyEditHint") : t("quickReplyAddHint")}
        initial={editing?.text ?? ""}
        placeholder={t("quickReplyPlaceholder")}
        confirm={t("save")}
        error={sheetError}
        onSubmit={submitSheet}
        onClose={closeSheet}
        returnFocusRef={addTriggerRef}
      />
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, paddingBottom: 36, gap: 14 },
  hint: { fontSize: 13.5, lineHeight: 19 },
  emptyCard: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 18, gap: 6 },
  emptyTitle: { fontSize: 16, fontWeight: "700" },
  emptyBody: { fontSize: 13.5, lineHeight: 19 },
  list: { gap: 10 },
  card: {
    borderRadius: radius.lg,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 14,
    paddingVertical: 12,
    gap: 10,
  },
  itemText: { fontSize: 15, lineHeight: 21, fontWeight: "500" },
  actions: { flexDirection: "row", alignItems: "center", gap: 8 },
  actionsWrap: { flexWrap: "wrap" },
  iconBtn: {
    minWidth: 44,
    minHeight: 44,
    borderRadius: 12,
    alignItems: "center",
    justifyContent: "center",
  },
  limitHint: { fontSize: font.caption, lineHeight: 18 },
  footer: { gap: 10, marginTop: 4 },
  primaryBtn: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    minHeight: 48,
    borderRadius: 24,
    paddingHorizontal: 18,
    paddingVertical: 12,
  },
  primaryText: { fontSize: 15.5, fontWeight: "700" },
  secondaryBtn: {
    alignItems: "center",
    justifyContent: "center",
    minHeight: 46,
    borderRadius: 23,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 18,
    paddingVertical: 10,
  },
  secondaryText: { fontSize: 15, fontWeight: "600" },
});
