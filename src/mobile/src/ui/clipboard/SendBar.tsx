import { useState } from "react";
import { Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { sendable, type ClipAllowed } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { useLayoutMetrics } from "../layout.ts";

type Props = { allowed: ClipAllowed; online: boolean; palette: Palette; bottom: number; onSend: (how: "copy" | "paste", text: string) => Promise<boolean> };

export function SendBar({ allowed, online, palette, bottom, onSend }: Props) {
  const t = useText();
  const layout = useLayoutMetrics();
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const ready = online && sendable(draft) && !busy;
  const send = async (how: "copy" | "paste") => {
    setBusy(true);
    if (await onSend(how, draft)) setDraft("");
    setBusy(false);
  };
  const hint = !allowed.write ? t("clipSendOff") : !allowed.control ? t("clipPasteOff") : null;
  return (
    <View style={[styles.bar, { backgroundColor: palette.surface, borderColor: palette.border, paddingBottom: Math.max(bottom, 12) }]}>
      <TextInput
        value={draft}
        onChangeText={setDraft}
        editable={online && allowed.write}
        multiline
        maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY}
        placeholder={t("clipSendPlaceholder")}
        placeholderTextColor={palette.subtle}
        style={[styles.field, { color: palette.text, backgroundColor: palette.group }]}
      />
      {hint ? <Text style={[styles.hint, { color: palette.textMuted }]}>{hint}</Text> : null}
      <View style={[styles.row, layout.singleColumn ? styles.rowStack : null]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("clipCopyToComputer")}
          disabled={!ready || !allowed.write}
          onPress={() => void send("copy")}
          style={[styles.btn, layout.singleColumn ? styles.btnStack : null, styles.line, { borderColor: palette.border, opacity: ready && allowed.write ? 1 : 0.4 }]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.btnText, { color: palette.text }]}>{t("clipCopyToComputer")}</Text>
        </Pressable>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("clipPasteAtCursor")}
          disabled={!ready || !allowed.control}
          onPress={() => void send("paste")}
          style={[styles.btn, layout.singleColumn ? styles.btnStack : null, { backgroundColor: palette.ink, opacity: ready && allowed.control ? 1 : 0.4 }]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.btnText, { color: palette.onInk }]}>{t("clipPasteAtCursor")}</Text>
        </Pressable>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingTop: 12, gap: 10 },
  field: { minHeight: 44, maxHeight: 120, borderRadius: 16, paddingHorizontal: 14, paddingTop: 12, paddingBottom: 12, fontSize: 15 },
  hint: { fontSize: 12, lineHeight: 17 },
  row: { flexDirection: "row", gap: 10 },
  rowStack: { flexDirection: "column" },
  btn: { flex: 1, minHeight: 44, paddingVertical: 10, borderRadius: 22, alignItems: "center", justifyContent: "center", paddingHorizontal: 14 },
  btnStack: { flex: 0, width: "100%" },
  line: { borderWidth: 1 },
  btnText: { fontSize: 14, fontWeight: "700", textAlign: "center" },
});
