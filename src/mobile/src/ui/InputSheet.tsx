import { useEffect, useState, type ReactNode } from "react";
import { ActivityIndicator, KeyboardAvoidingView, Modal, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { useText } from "../i18n/useText.ts";
import { useTheme } from "../theme/useTheme.ts";
import { FONT_SCALE_TITLE } from "./fontScale.ts";
import { MODAL_MAX_WIDTH, useLayoutMetrics } from "./layout.ts";
import { useModalFocus, type FocusTargetRef } from "./useModalFocus.ts";
import { useReducedMotion } from "./useReducedMotion.ts";

type Props = {
  visible: boolean;
  title: string;
  hint: string;
  initial: string;
  placeholder?: string;
  multiline?: boolean;
  confirm: string;
  busy?: boolean;
  error?: string | null;
  extra?: ReactNode;
  onSubmit: (value: string) => void;
  onClose: () => void;
  returnFocusRef?: FocusTargetRef;
};

export function InputSheet({ visible, title, hint, initial, placeholder, multiline = false, confirm, busy = false, error, extra, onSubmit, onClose, returnFocusRef }: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const layout = useLayoutMetrics();
  const titleRef = useModalFocus(visible, returnFocusRef);
  const [value, setValue] = useState(initial);
  useEffect(() => {
    if (visible) setValue(initial);
  }, [visible, initial]);
  const ready = value.trim().length > 0 && !busy;
  return (
    <Modal visible={visible} transparent animationType={reduced ? "none" : "fade"} onRequestClose={onClose}>
      <KeyboardAvoidingView behavior="padding" style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} style={StyleSheet.absoluteFill} onPress={onClose} />
        <View accessibilityViewIsModal style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
            {title}
          </Text>
          <Text style={[styles.hint, { color: palette.textMuted }]}>{hint}</Text>
          <TextInput
            value={value}
            onChangeText={setValue}
            placeholder={placeholder}
            placeholderTextColor={palette.subtle}
            autoCapitalize="none"
            autoCorrect={false}
            autoFocus={!multiline}
            multiline={multiline}
            style={[styles.input, multiline ? styles.multiline : null, { color: palette.text, backgroundColor: palette.group, borderColor: palette.border }]}
          />
          {error ? <Text style={[styles.error, { color: palette.danger }]}>{error}</Text> : null}
          {extra}
          <View style={[styles.row, layout.singleColumn ? styles.rowStack : null]}>
            <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} onPress={onClose} style={[styles.button, layout.singleColumn ? styles.buttonStack : null, { backgroundColor: palette.fill }]}>
              <Text style={[styles.buttonText, { color: palette.text }]}>{t("cancel")}</Text>
            </Pressable>
            <Pressable accessibilityRole="button" accessibilityLabel={confirm} accessibilityState={{ disabled: !ready, busy }} disabled={!ready} onPress={() => onSubmit(value)} style={[styles.button, layout.singleColumn ? styles.buttonStack : null, { backgroundColor: palette.ink, opacity: ready || busy ? 1 : 0.4 }]}>
              {busy ? <ActivityIndicator color={palette.onInk} /> : <Text style={[styles.buttonText, { color: palette.onInk }]}>{confirm}</Text>}
            </Pressable>
          </View>
        </View>
      </KeyboardAvoidingView>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "center", alignItems: "center", padding: 20, backgroundColor: "rgba(0,0,0,0.35)" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 10 },
  title: { fontSize: 20, fontWeight: "800" },
  hint: { fontSize: 14, lineHeight: 20 },
  input: { minHeight: 46, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingVertical: 12, fontSize: 15, marginTop: 4 },
  multiline: { minHeight: 96, textAlignVertical: "top", fontSize: 13 },
  error: { fontSize: 13, lineHeight: 18 },
  row: { flexDirection: "row", gap: 10, marginTop: 6 },
  rowStack: { flexDirection: "column" },
  button: { flex: 1, minHeight: 48, paddingVertical: 10, paddingHorizontal: 14, borderRadius: 24, alignItems: "center", justifyContent: "center" },
  buttonStack: { flex: 0, width: "100%" },
  buttonText: { fontSize: 16, fontWeight: "600", textAlign: "center" },
});
