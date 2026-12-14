import { ActivityIndicator, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import { voiceErrorTextKey } from "./speechNative.ts";
import type { VoiceState } from "./voiceMachine.ts";
import { voiceCardMaxHeight } from "./voiceText.ts";

const BAR_WEIGHTS = [0.45, 0.85, 1, 0.72, 0.5];
const BODY_FONT_MAX = FONT_SCALE_COMPACT_BODY;
const BUTTON_FONT_MAX = FONT_SCALE_CONTROL;

type Props = {
  state: VoiceState;
  liveText: string;
  onStop: () => void;
  onCancel: () => void;
  onRetry: () => void;
  onDismiss: () => void;
  onOpenSettings: () => void;
  onToggleLocale: () => void;
};

export function VoiceBar({
  state,
  liveText,
  onStop,
  onCancel,
  onRetry,
  onDismiss,
  onOpenSettings,
  onToggleLocale,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const { height: windowHeight } = useWindowDimensions();
  const maxHeight = voiceCardMaxHeight(windowHeight);

  if (state.phase === "idle") return null;

  const currentLangLabel = state.locale === "zh-CN" ? t("voiceLangZh") : t("voiceLangEn");
  const nextLangLabel = state.locale === "zh-CN" ? t("voiceLangEn") : t("voiceLangZh");

  if (state.phase === "cancelled") {
    return (
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]} accessibilityLiveRegion="polite">
        <Text maxFontSizeMultiplier={BODY_FONT_MAX} style={[styles.statusText, { color: palette.textMuted }]}>{t("voiceCancelled")}</Text>
      </View>
    );
  }

  if (state.phase === "error" && state.error) {
    const message = t(voiceErrorTextKey(state.error, state.preservedText.length > 0));
    const isPermission = state.error === "permission";
    const isLanguage = state.error === "language";
    return (
      <ScrollView
        bounces={false}
        nestedScrollEnabled
        style={[styles.cardScroll, { maxHeight, backgroundColor: palette.surface, borderColor: palette.border }]}
        contentContainerStyle={styles.cardInner}
        accessibilityLiveRegion="polite"
      >
        <View style={styles.errorHead}>
          <Icon name={isPermission ? "lock" : "mic"} size={16} color={palette.danger} />
          <Text maxFontSizeMultiplier={BODY_FONT_MAX} style={[styles.errorText, { color: palette.text }]}>{message}</Text>
        </View>
        <View style={styles.actions}>
          {isPermission ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("voiceOpenSettings")}
              onPress={onOpenSettings}
              style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.8 : 1 }]}
            >
              <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.onInk }]}>{t("voiceOpenSettings")}</Text>
            </Pressable>
          ) : null}
          {isLanguage ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("voiceSwitchLangA11y", { current: currentLangLabel, next: nextLangLabel })}
              onPress={onToggleLocale}
              style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.8 : 1 }]}
            >
              <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.onInk }]}>{nextLangLabel}</Text>
            </Pressable>
          ) : null}
          {state.error !== "no-service" && !isLanguage ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("voiceRetry")}
              onPress={onRetry}
              style={({ pressed }) => [
                styles.actionBtn,
                { backgroundColor: isPermission ? palette.fill : palette.ink, opacity: pressed ? 0.8 : 1 },
              ]}
            >
              <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: isPermission ? palette.text : palette.onInk }]}>{t("voiceRetry")}</Text>
            </Pressable>
          ) : null}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("voiceClose")}
            onPress={onDismiss}
            style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.8 : 1 }]}
          >
            <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.text }]}>{t("voiceClose")}</Text>
          </Pressable>
        </View>
      </ScrollView>
    );
  }

  const cancelArmed = state.phase === "listening" && state.cancelArmed;
  const accent = cancelArmed ? palette.danger : palette.run;
  const statusLabel =
    state.phase === "requesting"
      ? t("voiceRequesting")
      : state.phase === "processing"
        ? t("voiceProcessing")
        : cancelArmed
          ? t("voiceReleaseCancelHint")
          : state.mode === "tap"
            ? t("voiceTapHint")
            : t("voiceHoldHint");

  return (
    <ScrollView
      bounces={false}
      nestedScrollEnabled
      style={[styles.cardScroll, { maxHeight, backgroundColor: palette.surface, borderColor: cancelArmed ? palette.danger : palette.border }]}
      contentContainerStyle={styles.cardInner}
      accessibilityLiveRegion="polite"
    >
      <View style={styles.topRow}>
        <View style={styles.meterWrap}>
          {state.phase === "requesting" || state.phase === "processing" ? (
            <ActivityIndicator size="small" color={palette.textMuted} />
          ) : (
            <View style={styles.bars} accessible={false}>
              {BAR_WEIGHTS.map((weight, index) => {
                const level = reduced ? 0.45 : Math.max(0.22, state.volume * weight);
                const height = Math.round(6 + level * 14);
                return <View key={index} style={[styles.bar, { height, backgroundColor: accent }]} />;
              })}
            </View>
          )}
          <Text numberOfLines={2} maxFontSizeMultiplier={BODY_FONT_MAX} style={[styles.statusText, { color: cancelArmed ? palette.danger : palette.textMuted }]}>
            {statusLabel}
          </Text>
        </View>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("voiceSwitchLangA11y", { current: currentLangLabel, next: nextLangLabel })}
          onPress={onToggleLocale}
          style={({ pressed }) => [styles.langBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.75 : 1 }]}
        >
          <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.langText, { color: palette.text }]}>{currentLangLabel}</Text>
        </Pressable>
      </View>

      {liveText ? (
        <Text numberOfLines={3} maxFontSizeMultiplier={BODY_FONT_MAX} style={[styles.transcript, { color: palette.text }]}>
          {liveText}
        </Text>
      ) : null}

      {state.phase === "listening" && state.mode === "tap" ? (
        <View style={styles.actions}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("voiceCancel")}
            onPress={onCancel}
            style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.8 : 1 }]}
          >
            <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.text }]}>{t("voiceCancel")}</Text>
          </Pressable>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("voiceStop")}
            onPress={onStop}
            style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.8 : 1 }]}
          >
            <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.onInk }]}>{t("voiceDone")}</Text>
          </Pressable>
        </View>
      ) : state.phase === "requesting" ? (
        <View style={styles.actions}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("voiceCancel")}
            onPress={onCancel}
            style={({ pressed }) => [styles.actionBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.8 : 1 }]}
          >
            <Text maxFontSizeMultiplier={BUTTON_FONT_MAX} style={[styles.actionText, { color: palette.text }]}>{t("voiceCancel")}</Text>
          </Pressable>
        </View>
      ) : null}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingVertical: 10, gap: 8 },
  cardScroll: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  cardInner: { paddingHorizontal: 12, paddingVertical: 10, gap: 8 },
  topRow: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  meterWrap: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8 },
  bars: { flexDirection: "row", alignItems: "center", gap: 3, height: 22 },
  bar: { width: 3, borderRadius: 2 },
  statusText: { flex: 1, fontSize: 13, lineHeight: 18, fontWeight: "600" },
  transcript: { fontSize: 15, lineHeight: 21 },
  langBtn: { minWidth: 44, minHeight: 44, paddingHorizontal: 12, paddingVertical: 8, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  langText: { fontSize: 13, fontWeight: "700" },
  errorHead: { flexDirection: "row", alignItems: "flex-start", gap: 8 },
  errorText: { flex: 1, fontSize: 13.5, lineHeight: 19 },
  actions: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  actionBtn: { minWidth: 44, minHeight: 44, paddingHorizontal: 14, paddingVertical: 8, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  actionText: { fontSize: 14, fontWeight: "600" },
});
