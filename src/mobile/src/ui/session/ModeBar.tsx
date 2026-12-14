import { useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import type { PromptChoice } from "../../core/promptOptions.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { useFocusTarget } from "../useModalFocus.ts";
import { effortLabel, PERMISSION_KEYS, RunSheet } from "./RunOptions.tsx";

type Props = { agent: string; seenModel?: string; efforts: string[]; models: string[]; permissions: string[]; choice: PromptChoice; onChange: (choice: PromptChoice) => void };

export function ModeBar({ agent, seenModel, efforts, models, permissions, choice, onChange }: Props) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  const barRef = useFocusTarget();
  if (efforts.length === 0 && models.length === 0 && permissions.length === 0) return null;
  const model = choice.model ?? seenModel ?? null;
  const effort = choice.effort ? effortLabel(t, choice.effort) : null;
  const permission = permissions.length ? (choice.permission ? t(PERMISSION_KEYS[choice.permission] ?? "permDefault") : t("modePermAuto")) : null;
  const parts = [model, effort].filter((part): part is string => Boolean(part));
  const summary = [agent, ...parts, permission].filter(Boolean).join(" · ");
  return (
    <>
      <Pressable
        ref={barRef}
        accessibilityRole="button"
        accessibilityLabel={t("sessionRunChange", { value: summary })}
        onPress={() => setOpen(true)}
        style={({ pressed }) => [styles.bar, { backgroundColor: palette.surface, borderColor: palette.border, opacity: pressed ? 0.7 : 1 }]}
      >
        <Icon name="chat" size={14} color={palette.textMuted} />
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.text, { color: palette.textMuted }]}>
          <Text style={[styles.agent, { color: palette.text }]}>{agent}</Text>
          {parts.map((part) => ` · ${part}`).join("")}
        </Text>
        {permission ? (
          <View style={[styles.perm, { backgroundColor: choice.permission && choice.permission !== "default" ? palette.successSoft : palette.fill }]}>
            <Icon name="shield" size={12} color={palette.text} />
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.permText, { color: palette.text }]}>
              {permission}
            </Text>
          </View>
        ) : null}
        <Icon name="down" size={13} color={palette.subtle} />
      </Pressable>
      <RunSheet open={open} onClose={() => setOpen(false)} efforts={efforts} models={models} permissions={permissions} choice={choice} onChange={onChange} returnFocusRef={barRef} />
    </>
  );
}

const styles = StyleSheet.create({
  bar: { flexDirection: "row", alignItems: "center", gap: 7, minHeight: 44, paddingHorizontal: 12, paddingVertical: 6, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  text: { flex: 1, minWidth: 0, fontSize: 12.5, fontWeight: "600" },
  agent: { fontWeight: "700" },
  perm: { flexDirection: "row", alignItems: "center", gap: 4, maxWidth: 160, minHeight: 24, paddingHorizontal: 8, paddingVertical: 3, borderRadius: 12 },
  permText: { fontSize: 11.5, fontWeight: "700", flexShrink: 1 },
});
