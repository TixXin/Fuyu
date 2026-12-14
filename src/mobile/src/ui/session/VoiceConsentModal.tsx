import { Modal, Platform, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { MODAL_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

type Props = {
  open: boolean;
  onAllow: () => void;
  onDecline: () => void;
  returnFocusRef?: FocusTargetRef;
};

export function VoiceConsentModal({ open, onAllow, onDecline, returnFocusRef }: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(open, returnFocusRef);
  const { height } = useWindowDimensions();
  const body = Platform.OS === "ios" ? t("voiceConsentBodyIos") : t("voiceConsentBodyAndroid");

  return (
    <Modal visible={open} transparent animationType={reduced ? "none" : "fade"} onRequestClose={onDecline}>
      <View style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("voiceConsentDecline")} style={StyleSheet.absoluteFill} onPress={onDecline} />
        <ScrollView
          accessibilityViewIsModal
          bounces={false}
          style={[styles.card, { maxHeight: Math.round(height * 0.84), backgroundColor: palette.surface, borderColor: palette.border }]}
          contentContainerStyle={styles.cardInner}
        >
          <View style={[styles.badge, { backgroundColor: palette.fill }]}>
            <Icon name="mic" size={20} color={palette.text} />
          </View>
          <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
            {t("voiceConsentTitle")}
          </Text>
          <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.body, { color: palette.textMuted }]}>{body}</Text>
          <View style={styles.actions}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("voiceConsentAllow")}
              onPress={onAllow}
              style={({ pressed }) => [styles.primary, { backgroundColor: palette.ink, opacity: pressed ? 0.82 : 1 }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.primaryText, { color: palette.onInk }]}>{t("voiceConsentAllow")}</Text>
            </Pressable>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("voiceConsentDecline")}
              onPress={onDecline}
              style={({ pressed }) => [styles.secondary, { backgroundColor: palette.fill, opacity: pressed ? 0.82 : 1 }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.secondaryText, { color: palette.text }]}>{t("voiceConsentDecline")}</Text>
            </Pressable>
          </View>
        </ScrollView>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "center", alignItems: "center", padding: 20, backgroundColor: "rgba(0,0,0,0.42)" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: 24, borderWidth: StyleSheet.hairlineWidth },
  cardInner: { padding: 20, gap: 12 },
  badge: { width: 42, height: 42, borderRadius: 21, alignItems: "center", justifyContent: "center" },
  title: { fontSize: 18, lineHeight: 24, fontWeight: "700" },
  body: { fontSize: 14.5, lineHeight: 21 },
  actions: { gap: 10, marginTop: 4 },
  primary: { minHeight: 46, borderRadius: 23, alignItems: "center", justifyContent: "center", paddingHorizontal: 16, paddingVertical: 10 },
  primaryText: { fontSize: 15, fontWeight: "700" },
  secondary: { minHeight: 44, borderRadius: 22, alignItems: "center", justifyContent: "center", paddingHorizontal: 16, paddingVertical: 10 },
  secondaryText: { fontSize: 15, fontWeight: "600" },
});
