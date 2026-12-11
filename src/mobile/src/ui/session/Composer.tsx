import { useState, type ReactNode } from "react";
import { ActivityIndicator, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

type Props = { placeholder: string; disabledText: string | null; hint?: string | null; accessory?: ReactNode; onSend: (text: string) => Promise<string | null> };

export function Composer({ placeholder, disabledText, hint = null, accessory, onSend }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const [value, setValue] = useState("");
  const [sending, setSending] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const ready = value.trim().length > 0 && !sending && !disabledText;
  const send = async () => {
    if (!ready) return;
    setSending(true);
    setProblem(null);
    const failure = await onSend(value.trim());
    setSending(false);
    if (failure) setProblem(failure);
    else setValue("");
  };
  return (
    <View style={[styles.wrap, { paddingBottom: Math.max(insets.bottom, 10), backgroundColor: palette.background, borderTopColor: palette.border }]}>
      {problem || disabledText || hint ? <Text style={[styles.note, { color: problem ? palette.danger : palette.textMuted }]}>{problem ?? disabledText ?? hint}</Text> : null}
      {disabledText ? null : accessory}
      <View style={styles.row}>
        <TextInput
          value={value}
          onChangeText={setValue}
          editable={!disabledText}
          multiline
          placeholder={placeholder}
          placeholderTextColor={palette.subtle}
          style={[styles.input, { color: palette.text, backgroundColor: palette.surface, borderColor: palette.border }]}
        />
        <Pressable accessibilityRole="button" accessibilityLabel={t("sessionSend")} disabled={!ready} onPress={send} style={[styles.send, { backgroundColor: palette.ink, opacity: ready || sending ? 1 : 0.35 }]}>
          {sending ? <ActivityIndicator color={palette.onInk} /> : <Icon name="send" size={18} color={palette.onInk} />}
        </Pressable>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingTop: 10, gap: 6 },
  note: { fontSize: 12.5, lineHeight: 17, paddingHorizontal: 4 },
  row: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  input: { flex: 1, minHeight: 44, maxHeight: 140, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingTop: 12, paddingBottom: 12, fontSize: 15 },
  send: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
});
