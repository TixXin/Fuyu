import { usePathname } from "expo-router";
import { useEffect, useState } from "react";
import { AppState, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { pushController } from "../../push/index.ts";
import { notificationsActive } from "../../push/notifyState.ts";
import { usePushState } from "../../push/usePushState.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { MODAL_MAX_WIDTH } from "../layout.ts";
import { resolvePromptMaxHeight, resolvePromptMode, shouldStackPromptActions } from "./permissionPromptState.ts";

const SHOWN_ON = new Set(["/", "/approvals", "/clipboard", "/computer", "/todos"]);

export function PermissionPrompt() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const { width, height, fontScale } = useWindowDimensions();
  const state = usePushState();
  const snap = useConnection();
  const path = usePathname();
  const [deniedFeedback, setDeniedFeedback] = useState(false);

  useEffect(() => {
    if (!deniedFeedback) return undefined;
    if (state.permission === "granted") {
      setDeniedFeedback(false);
      void pushController.dismissPrompt();
      return undefined;
    }
    const sub = AppState.addEventListener("change", (next) => {
      if (next === "active") void pushController.refreshPermission();
    });
    return () => sub.remove();
  }, [deniedFeedback, state.permission]);

  const mode = resolvePromptMode({
    ready: state.ready,
    supported: state.supported,
    permission: state.permission,
    enabled: notificationsActive(state.prefs, state.permission),
    promptDismissed: state.prefs.promptDismissed,
    sawApproval: state.prefs.sawApproval,
    onboarded: Boolean(snap.paired?.onboarded),
    onSupportedTab: SHOWN_ON.has(path),
    deniedFeedback,
  });

  if (mode === "hidden") return null;

  const bottomOffset = insets.bottom + 72;
  const maxHeight = resolvePromptMaxHeight({ windowHeight: height, topInset: insets.top, bottomOffset });
  const stacked = shouldStackPromptActions(fontScale, width);

  const dismiss = () => {
    setDeniedFeedback(false);
    void pushController.dismissPrompt();
  };

  const turnOn = async () => {
    const result = await pushController.enable();
    if (result === "denied") {
      setDeniedFeedback(true);
      return;
    }
    setDeniedFeedback(false);
    await pushController.dismissPrompt();
  };

  const primaryLabel = mode === "denied" ? t("pushOpenSettings") : t("pushPromptOn");
  const secondaryLabel = mode === "denied" ? t("demoGotIt") : t("pushPromptLater");
  const primaryPress = mode === "denied" ? () => void pushController.openSettings() : () => void turnOn();

  const primaryButton = (
    <Pressable
      accessibilityLabel={primaryLabel}
      accessibilityRole="button"
      onPress={primaryPress}
      style={[styles.on, stacked && styles.fullButton, { backgroundColor: palette.ink }]}
    >
      <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.primaryText, { color: palette.onInk }]}>
        {primaryLabel}
      </Text>
    </Pressable>
  );

  const secondaryButton = (
    <Pressable
      accessibilityLabel={secondaryLabel}
      accessibilityRole="button"
      onPress={dismiss}
      style={[styles.later, stacked && styles.fullButton]}
    >
      <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.secondaryText, { color: palette.textMuted }]}>
        {secondaryLabel}
      </Text>
    </Pressable>
  );

  return (
    <View pointerEvents="box-none" style={[styles.wrap, { bottom: bottomOffset }]}>
      <View
        accessibilityViewIsModal={false}
        style={[styles.card, { maxHeight, backgroundColor: palette.surface, borderColor: palette.border }]}
      >
        <ScrollView style={styles.scroll} contentContainerStyle={styles.scrollContent} bounces={false}>
          <Text accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
            {mode === "denied" ? t("pushPromptDeniedTitle") : t("pushPromptTitle")}
          </Text>
          <Text style={[styles.body, { color: palette.textMuted }]}>
            {mode === "denied" ? t("pushDenied") : t("pushPromptBody")}
          </Text>
        </ScrollView>
        <View style={[styles.actions, stacked && styles.actionsStacked]}>
          {stacked ? (
            <>
              {primaryButton}
              {secondaryButton}
            </>
          ) : (
            <>
              {secondaryButton}
              {primaryButton}
            </>
          )}
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { position: "absolute", left: 0, right: 0, paddingHorizontal: space.lg, alignItems: "center" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.sm, overflow: "hidden" },
  scroll: { flexShrink: 1 },
  scrollContent: { gap: space.xs },
  title: { fontSize: font.title, fontWeight: "700" },
  body: { fontSize: font.body, lineHeight: 21 },
  actions: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", alignItems: "center", gap: space.sm, paddingTop: space.xs },
  actionsStacked: { flexDirection: "column", alignItems: "stretch" },
  later: { minHeight: 44, minWidth: 44, justifyContent: "center", alignItems: "center", paddingHorizontal: space.md, paddingVertical: space.xs },
  on: { minHeight: 44, minWidth: 44, borderRadius: radius.pill, justifyContent: "center", alignItems: "center", paddingHorizontal: space.xl, paddingVertical: space.xs },
  fullButton: { width: "100%" },
  primaryText: { fontSize: font.body, fontWeight: "600", textAlign: "center" },
  secondaryText: { fontSize: font.body, textAlign: "center" },
});
