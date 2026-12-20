import * as Clipboard from "expo-clipboard";
import { useState } from "react";
import { Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { sendable, type ClipAllowed } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticError, hapticSuccess, hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { useLayoutMetrics } from "../layout.ts";

type Props = {
  allowed: ClipAllowed;
  online: boolean;
  palette: Palette;
  bottom: number;
  canSendImage?: boolean;
  imageBusy?: boolean;
  onPickImage?: () => void;
  onNotice?: (message: string) => void;
  onSend: (how: "copy" | "paste", text: string) => Promise<boolean>;
};

export function SendBar({ allowed, online, palette, bottom, canSendImage = false, imageBusy = false, onPickImage, onNotice, onSend }: Props) {
  const t = useText();
  const layout = useLayoutMetrics();
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [focused, setFocused] = useState(false);
  const ready = online && sendable(draft) && !busy;

  const send = async (how: "copy" | "paste") => {
    setBusy(true);
    const ok = await onSend(how, draft);
    if (ok) {
      hapticSuccess();
      setDraft("");
    } else {
      hapticError();
    }
    setBusy(false);
  };

  const pasteFromPhone = async () => {
    hapticTap();
    try {
      const text = await Clipboard.getStringAsync();
      if (!text.trim()) {
        onNotice?.(t("clipPhoneEmpty"));
        return;
      }
      setDraft(text);
    } catch {
      onNotice?.(t("clipPhoneEmpty"));
    }
  };

  const hint = !allowed.write ? t("clipSendOff") : !allowed.control ? t("clipPasteOff") : null;
  const canPastePhone = online && allowed.write && !draft.trim();

  return (
    <View style={[styles.bar, { backgroundColor: palette.surface, borderColor: palette.border, paddingBottom: Math.max(bottom, 12) }]}>
      <View style={styles.inputRow}>
        <TextInput
          value={draft}
          onChangeText={setDraft}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          editable={online && allowed.write}
          multiline
          maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY}
          placeholder={t("clipSendPlaceholder")}
          placeholderTextColor={palette.subtle}
          style={[
            styles.field,
            {
              color: palette.text,
              backgroundColor: palette.group,
              borderColor: focused ? palette.ink : "transparent",
            },
          ]}
        />
        {canSendImage && onPickImage ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("clipSendImage")}
            disabled={imageBusy}
            onPress={() => {
              hapticTap();
              onPickImage();
            }}
            style={({ pressed }) => [
              styles.pasteBtn,
              {
                backgroundColor: pressed ? palette.fill : palette.group,
                borderColor: palette.border,
                opacity: imageBusy ? 0.45 : 1,
              },
            ]}
          >
            <Icon name="image" size={18} color={palette.text} />
          </Pressable>
        ) : null}
        {canPastePhone ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("clipPastePhone")}
            onPress={() => void pasteFromPhone()}
            style={({ pressed }) => [styles.pasteBtn, { backgroundColor: pressed ? palette.fill : palette.group, borderColor: palette.border }]}
          >
            <Icon name="clip" size={16} color={palette.text} />
          </Pressable>
        ) : null}
      </View>
      {hint ? <Text style={[styles.hint, { color: palette.textMuted }]}>{hint}</Text> : null}
      <View style={[styles.row, layout.singleColumn ? styles.rowStack : null]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("clipCopyToComputer")}
          disabled={!ready || !allowed.write}
          onPress={() => void send("copy")}
          style={({ pressed }) => [
            styles.btn,
            layout.singleColumn ? styles.btnStack : null,
            styles.line,
            { borderColor: palette.border, opacity: ready && allowed.write ? (pressed ? 0.78 : 1) : 0.4 },
          ]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.btnText, { color: palette.text }]}>{t("clipCopyToComputer")}</Text>
        </Pressable>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("clipPasteAtCursor")}
          disabled={!ready || !allowed.control}
          onPress={() => void send("paste")}
          style={({ pressed }) => [
            styles.btn,
            layout.singleColumn ? styles.btnStack : null,
            { backgroundColor: palette.ink, opacity: ready && allowed.control ? (pressed ? 0.85 : 1) : 0.4 },
          ]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.btnText, { color: palette.onInk }]}>{t("clipPasteAtCursor")}</Text>
        </Pressable>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingTop: 12, gap: 10 },
  inputRow: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  field: { flex: 1, minHeight: 44, maxHeight: 120, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingTop: 12, paddingBottom: 12, fontSize: 15 },
  pasteBtn: { width: 44, height: 44, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  hint: { fontSize: 12, lineHeight: 17 },
  row: { flexDirection: "row", gap: 10 },
  rowStack: { flexDirection: "column" },
  btn: { flex: 1, minHeight: 44, paddingVertical: 10, borderRadius: 22, alignItems: "center", justifyContent: "center", paddingHorizontal: 14 },
  btnStack: { flex: 0, width: "100%" },
  line: { borderWidth: 1 },
  btnText: { fontSize: 14, fontWeight: "700", textAlign: "center" },
});
