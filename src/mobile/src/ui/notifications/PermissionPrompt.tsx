import { usePathname } from "expo-router";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { pushController } from "../../push/index.ts";
import { usePushState } from "../../push/usePushState.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_TITLE } from "../fontScale.ts";
import { MODAL_MAX_WIDTH } from "../layout.ts";

const SHOWN_ON = new Set(["/", "/approvals", "/todos"]);

export function PermissionPrompt() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const state = usePushState();
  const snap = useConnection();
  const path = usePathname();
  const show = state.ready && state.supported && state.permission !== "denied" && !state.prefs.enabled && !state.prefs.promptDismissed && state.prefs.sawApproval && Boolean(snap.paired?.onboarded) && SHOWN_ON.has(path);
  if (!show) return null;
  return (
    <View pointerEvents="box-none" style={[styles.wrap, { bottom: insets.bottom + 72 }]}>
      <View accessibilityViewIsModal={false} style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Text accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
          {t("pushPromptTitle")}
        </Text>
        <Text style={[styles.body, { color: palette.textMuted }]}>{t("pushPromptBody")}</Text>
        <View style={styles.actions}>
          <Pressable accessibilityLabel={t("pushPromptLater")} accessibilityRole="button" onPress={() => void pushController.dismissPrompt()} style={styles.later}>
            <Text style={{ color: palette.textMuted, fontSize: font.body }}>{t("pushPromptLater")}</Text>
          </Pressable>
          <Pressable accessibilityLabel={t("pushPromptOn")} accessibilityRole="button" onPress={() => void pushController.enable().then(() => pushController.dismissPrompt())} style={[styles.on, { backgroundColor: palette.ink }]}>
            <Text style={{ color: palette.onInk, fontSize: font.body, fontWeight: "600" }}>{t("pushPromptOn")}</Text>
          </Pressable>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { position: "absolute", left: 0, right: 0, paddingHorizontal: space.lg, alignItems: "center" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.sm },
  title: { fontSize: font.title, fontWeight: "700" },
  body: { fontSize: font.body, lineHeight: 21 },
  actions: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", alignItems: "center", gap: space.md, marginTop: space.xs },
  later: { minHeight: 44, minWidth: 44, justifyContent: "center", paddingHorizontal: space.md },
  on: { minHeight: 44, minWidth: 44, borderRadius: radius.pill, justifyContent: "center", paddingHorizontal: space.xl },
});
