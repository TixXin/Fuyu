import { Pressable, ScrollView, StyleSheet, Text, useWindowDimensions } from "react-native";
import type { QuickReplyItem } from "../../core/quickReplies.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticSelect, hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

type Props = {
  items: readonly QuickReplyItem[];
  disabled?: boolean;
  onInsert: (text: string) => void;
  onQuickSend: (text: string) => void;
  onManage?: () => void;
};

export function QuickReplyBar({ items, disabled = false, onInsert, onQuickSend, onManage }: Props) {
  const palette = useTheme();
  const t = useText();
  const { width } = useWindowDimensions();
  if (!items.length) return null;

  const chipMaxWidth = Math.max(140, Math.min(240, width - 84));

  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={styles.strip}
    >
      {items.map((item) => (
        <Pressable
          key={item.id}
          accessibilityRole="button"
          accessibilityLabel={item.text}
          accessibilityHint={t("quickReplyChipHint")}
          accessibilityState={{ disabled }}
          disabled={disabled}
          delayLongPress={400}
          onPress={() => {
            hapticTap();
            onInsert(item.text);
          }}
          onLongPress={() => {
            hapticSelect();
            onQuickSend(item.text);
          }}
          style={({ pressed }) => [
            styles.chip,
            {
              maxWidth: chipMaxWidth,
              backgroundColor: palette.surface,
              borderColor: palette.border,
              opacity: disabled ? 0.5 : pressed ? 0.72 : 1,
            },
          ]}
        >
          <Text numberOfLines={1} ellipsizeMode="tail" maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.chipText, { color: palette.text }]}>
            {item.text}
          </Text>
        </Pressable>
      ))}
      {onManage ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("quickReplyManage")}
          disabled={disabled}
          onPress={() => {
            hapticTap();
            onManage();
          }}
          style={({ pressed }) => [
            styles.manageBtn,
            {
              backgroundColor: palette.surface,
              borderColor: palette.border,
              opacity: disabled ? 0.5 : pressed ? 0.72 : 1,
            },
          ]}
        >
          <Icon name="edit" size={16} color={palette.textMuted} />
        </Pressable>
      ) : null}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  strip: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 2 },
  chip: {
    minHeight: 44,
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderRadius: 22,
    borderWidth: StyleSheet.hairlineWidth,
    alignItems: "center",
    justifyContent: "center",
  },
  chipText: { fontSize: 13.5, fontWeight: "600", lineHeight: 18 },
  manageBtn: {
    minWidth: 44,
    minHeight: 44,
    borderRadius: 22,
    borderWidth: StyleSheet.hairlineWidth,
    alignItems: "center",
    justifyContent: "center",
  },
});
