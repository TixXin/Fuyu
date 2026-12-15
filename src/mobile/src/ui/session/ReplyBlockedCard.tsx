import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import type { ReplyActionKind, ReplyBlock } from "./replyState.ts";

type Props = {
  block: ReplyBlock;
  agent: string;
  checking?: boolean;
  onAction: (kind: ReplyActionKind) => void;
};

export function ReplyBlockedCard({ block, agent, checking = false, onAction }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const action = block.action;
  const busy = checking && action?.kind === "recheck";
  const buttonLabel = action ? (busy ? t("replyActionRechecking") : t(action.labelKey)) : null;

  return (
    <View style={[styles.wrap, { paddingBottom: Math.max(insets.bottom, 12), backgroundColor: palette.background, borderTopColor: palette.border }]}>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <View style={styles.header}>
          <Icon name="info" size={16} color={palette.textMuted} />
          <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.title, { color: palette.text }]}>
            {t(block.titleKey, { agent })}
          </Text>
        </View>
        {block.bodyKey ? (
          <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.body, { color: palette.textMuted }]}>
            {t(block.bodyKey, { agent })}
          </Text>
        ) : null}
        {action && buttonLabel ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={buttonLabel}
            accessibilityHint={t(action.hintKey)}
            accessibilityState={{ disabled: busy, busy }}
            disabled={busy}
            onPress={() => onAction(action.kind)}
            style={({ pressed }) => [
              styles.button,
              { backgroundColor: palette.ink, opacity: busy ? 0.6 : pressed ? 0.8 : 1 },
            ]}
          >
            {busy ? <ActivityIndicator size="small" color={palette.onInk} /> : null}
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.buttonText, { color: palette.onInk }]}>
              {buttonLabel}
            </Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingTop: 10 },
  card: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 14, gap: 8 },
  header: { flexDirection: "row", alignItems: "flex-start", gap: 8 },
  title: { flex: 1, flexShrink: 1, fontSize: 14.5, lineHeight: 20, fontWeight: "700" },
  body: { fontSize: 13, lineHeight: 19 },
  button: { alignSelf: "flex-start", flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, minHeight: 44, minWidth: 44, paddingHorizontal: 16, paddingVertical: 10, borderRadius: 22, marginTop: 2 },
  buttonText: { fontSize: 14, lineHeight: 18, fontWeight: "700" },
});
