import { Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import type { PromptChoice } from "../../core/promptOptions.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { confirmAction } from "../confirm.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { MODAL_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

const EFFORT_KEYS: Record<string, TextKey> = { low: "effortLow", medium: "effortMedium", high: "effortHigh", xhigh: "effortXhigh", max: "effortMax" };

function Chips({ items, value, label, follow, onPick }: { items: string[]; value?: string; label: (item: string) => string; follow: string; onPick: (item?: string) => void }) {
  const palette = useTheme();
  const options: (string | undefined)[] = [undefined, ...items];
  return (
    <View style={styles.chips}>
      {options.map((item) => {
        const on = item === value;
        return (
          <Pressable
            key={item ?? ""}
            accessibilityRole="radio"
            accessibilityState={{ selected: on }}
            onPress={() => onPick(item)}
            style={[styles.chip, { backgroundColor: on ? palette.ink : palette.fill }]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>{item === undefined ? follow : label(item)}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

export const PERMISSION_KEYS: Record<string, TextKey> = { default: "permDefault", acceptEdits: "permAcceptEdits", plan: "permPlan" };

export function effortLabel(t: (key: TextKey) => string, item: string): string {
  return EFFORT_KEYS[item] ? t(EFFORT_KEYS[item]) : item;
}

type SheetProps = { open: boolean; onClose: () => void; efforts: string[]; models: string[]; permissions: string[]; choice: PromptChoice; onChange: (choice: PromptChoice) => void; returnFocusRef?: FocusTargetRef };

export function RunSheet({ open, onClose, efforts, models, permissions, choice, onChange, returnFocusRef }: SheetProps) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(open, returnFocusRef);
  const pickPermission = (permission?: string) => {
    if (permission === choice.permission) return;
    const name = permission ? t(PERMISSION_KEYS[permission] ?? "permDefault") : t("sessionRunFollow");
    confirmAction(t("permConfirmTitle", { mode: name }), t("permConfirmBody"), { ok: t("permConfirmOk"), cancel: t("cancel") }, () => onChange({ ...choice, permission }));
  };
  return (
    <Modal visible={open} transparent animationType={reduced ? "none" : "fade"} onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} style={StyleSheet.absoluteFill} onPress={onClose} />
        <View accessibilityViewIsModal style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
            {t("sessionRunTitle")}
          </Text>
          <ScrollView style={styles.body} contentContainerStyle={styles.bodyInner}>
            <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.hint, { color: palette.textMuted }]}>{t("sessionRunHint")}</Text>
            {models.length > 0 ? (
              <View style={styles.section}>
                <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.label, { color: palette.textMuted }]}>{t("sessionRunModel")}</Text>
                <Chips items={models} value={choice.model} label={(item) => item} follow={t("sessionRunFollow")} onPick={(model) => onChange({ ...choice, model })} />
              </View>
            ) : null}
            {efforts.length > 0 ? (
              <View style={styles.section}>
                <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.label, { color: palette.textMuted }]}>{t("sessionRunEffort")}</Text>
                <Chips items={efforts} value={choice.effort} label={(item) => effortLabel(t, item)} follow={t("sessionRunFollow")} onPick={(effort) => onChange({ ...choice, effort })} />
              </View>
            ) : null}
            {permissions.length > 0 ? (
              <View style={styles.section}>
                <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.label, { color: palette.textMuted }]}>{t("permTitle")}</Text>
                <Chips items={permissions} value={choice.permission} label={(item) => t(PERMISSION_KEYS[item] ?? "permDefault")} follow={t("sessionRunFollow")} onPick={pickPermission} />
                <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.foot, { color: palette.subtle }]}>{t("permNoBypass")}</Text>
              </View>
            ) : null}
          </ScrollView>
          <Pressable accessibilityRole="button" onPress={onClose} style={[styles.done, { backgroundColor: palette.ink }]}>
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.doneText, { color: palette.onInk }]}>{t("sessionRunDone")}</Text>
          </Pressable>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "flex-end", alignItems: "center", padding: 12, backgroundColor: "rgba(0,0,0,0.35)" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 8, maxHeight: "80%" },
  title: { fontSize: 19, fontWeight: "800" },
  hint: { fontSize: 13.5, lineHeight: 19 },
  body: { flexGrow: 0 },
  bodyInner: { gap: 16, paddingVertical: 8 },
  section: { gap: 8 },
  label: { fontSize: 12.5, fontWeight: "700" },
  foot: { fontSize: 12, lineHeight: 17 },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 8, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 14, fontWeight: "600", textAlign: "center" },
  done: { minHeight: 48, paddingVertical: 12, paddingHorizontal: 16, borderRadius: 24, alignItems: "center", justifyContent: "center", marginTop: 4 },
  doneText: { fontSize: 16, fontWeight: "600", textAlign: "center" },
});
