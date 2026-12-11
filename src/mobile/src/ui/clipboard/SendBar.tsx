import { useState } from "react";
import { Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { sendable, type ClipAllowed } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";

type Props = { allowed: ClipAllowed; online: boolean; palette: Palette; bottom: number; onSend: (how: "copy" | "paste", text: string) => Promise<boolean> };

export function SendBar({ allowed, online, palette, bottom, onSend }: Props) {
  const t = useText();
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
        placeholder={t("clipSendPlaceholder")}
        placeholderTextColor={palette.subtle}
        style={[styles.field, { color: palette.text, backgroundColor: palette.group }]}
      />
      {hint ? <Text style={[styles.hint, { color: palette.textMuted }]}>{hint}</Text> : null}
      <View style={styles.row}>
        <Pressable
          accessibilityRole="button"
          disabled={!ready || !allowed.write}
          onPress={() => void send("copy")}
          style={[styles.btn, styles.line, { borderColor: palette.border, opacity: ready && allowed.write ? 1 : 0.4 }]}
        >
          <Text numberOfLines={1} style={[styles.btnText, { color: palette.text }]}>{t("clipCopyToComputer")}</Text>
        </Pressable>
        <Pressable
          accessibilityRole="button"
          disabled={!ready || !allowed.control}
          onPress={() => void send("paste")}
          style={[styles.btn, { backgroundColor: palette.ink, opacity: ready && allowed.control ? 1 : 0.4 }]}
        >
          <Text numberOfLines={1} style={[styles.btnText, { color: palette.onInk }]}>{t("clipPasteAtCursor")}</Text>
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
  btn: { flex: 1, height: 42, borderRadius: 21, alignItems: "center", justifyContent: "center", paddingHorizontal: 12 },
  line: { borderWidth: 1 },
  btnText: { fontSize: 14, fontWeight: "700" },
});
