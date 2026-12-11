import { useState, type ReactNode } from "react";
import { StyleSheet, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { PrimaryButton } from "./PrimaryButton.tsx";
import { primaryAction, type PrimaryAction } from "./primaryAction.ts";

type Props = {
  placeholder: string;
  disabledText: string | null;
  hint?: string | null;
  accessory?: ReactNode;
  working?: boolean;
  onStop?: () => Promise<string | null>;
  onSend: (text: string) => Promise<string | null>;
};

export function Composer({ placeholder, disabledText, hint = null, accessory, working = false, onStop, onSend }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const hasText = value.trim().length > 0;
  const action = primaryAction({ hasText, working, canStop: Boolean(onStop), canVoice: false, locked: Boolean(disabledText) });
  const press = async (next: PrimaryAction) => {
    if (busy) return;
    setBusy(true);
    setProblem(null);
    const failure = next === "stop" ? await onStop?.() : next === "send" || next === "queue" ? await onSend(value.trim()) : null;
    setBusy(false);
    if (failure) setProblem(failure);
    else if (next !== "stop") setValue("");
  };
  const note = problem ?? disabledText ?? (action === "queue" ? t("composerQueueHint") : hint);
  return (
    <View style={[styles.wrap, { paddingBottom: Math.max(insets.bottom, 10), backgroundColor: palette.background, borderTopColor: palette.border }]}>
      {note ? <Text style={[styles.note, { color: problem ? palette.danger : palette.textMuted }]}>{note}</Text> : null}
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
        <PrimaryButton action={action} busy={busy} onPress={(next) => void press(next)} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingTop: 10, gap: 6 },
  note: { fontSize: 12.5, lineHeight: 17, paddingHorizontal: 4 },
  row: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  input: { flex: 1, minHeight: 44, maxHeight: 140, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingTop: 12, paddingBottom: 12, fontSize: 15 },
});
