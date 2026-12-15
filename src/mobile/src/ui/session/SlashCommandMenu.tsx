import { Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import {
  slashCommandDescription,
  slashMenuMaxHeight,
  type SlashCommandItem,
} from "../../core/slashCommands.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_BADGE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

type Props = {
  commands: readonly SlashCommandItem[];
  onSelect: (command: SlashCommandItem) => void;
  onDismiss: () => void;
};

export function SlashCommandMenu({ commands, onSelect, onDismiss }: Props) {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const { height } = useWindowDimensions();
  if (!commands.length) return null;

  const listMaxHeight = slashMenuMaxHeight(height);

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.header, { borderBottomColor: palette.border }]}>
        <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.headerText, { color: palette.textMuted }]}>
          {t("slashMenuTitle")}
        </Text>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("slashMenuClose")}
          onPress={() => {
            hapticTap();
            onDismiss();
          }}
          style={({ pressed }) => [styles.closeBtn, pressed && styles.pressed]}
        >
          <Icon name="close" size={16} color={palette.textMuted} />
        </Pressable>
      </View>
      <ScrollView
        keyboardShouldPersistTaps="handled"
        showsVerticalScrollIndicator
        style={{ maxHeight: listMaxHeight }}
      >
        {commands.map((cmd, index) => {
          const desc = slashCommandDescription(cmd, lang);
          const badge = cmd.source === "project"
            ? t("slashSourceProject")
            : cmd.source === "user"
              ? t("slashSourceUser")
              : null;
          const a11yLabel = desc
            ? t("slashCommandA11y", { name: cmd.name, desc })
            : t("slashCommandA11yPlain", { name: cmd.name });
          return (
            <Pressable
              key={cmd.name}
              accessibilityRole="button"
              accessibilityLabel={a11yLabel}
              onPress={() => {
                hapticTap();
                onSelect(cmd);
              }}
              style={({ pressed }) => [
                styles.row,
                index > 0 ? { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: palette.border } : null,
                pressed ? { backgroundColor: palette.fill } : null,
              ]}
            >
              <View style={styles.rowTop}>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.name, { color: palette.text }]}>
                  {cmd.name}
                </Text>
                {badge ? (
                  <View style={[styles.badge, { backgroundColor: palette.fill }]}>
                    <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_BADGE} style={[styles.badgeText, { color: palette.textMuted }]}>
                      {badge}
                    </Text>
                  </View>
                ) : null}
              </View>
              {desc ? (
                <Text numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.desc, { color: palette.textMuted }]}>
                  {desc}
                </Text>
              ) : null}
            </Pressable>
          );
        })}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  card: {
    borderRadius: 16,
    borderWidth: StyleSheet.hairlineWidth,
    overflow: "hidden",
  },
  header: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingLeft: 14,
    paddingRight: 4,
    minHeight: 44,
    borderBottomWidth: StyleSheet.hairlineWidth,
  },
  headerText: { fontSize: 12.5, fontWeight: "700" },
  closeBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.65 },
  row: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 10, justifyContent: "center", gap: 3 },
  rowTop: { flexDirection: "row", alignItems: "center", gap: 8 },
  name: { fontSize: 14.5, fontWeight: "700", flexShrink: 1 },
  badge: { paddingHorizontal: 7, paddingVertical: 2, borderRadius: 8 },
  badgeText: { fontSize: 11, fontWeight: "600" },
  desc: { fontSize: 12.5, lineHeight: 17 },
});
