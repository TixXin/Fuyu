import type { ReactNode } from "react";
import { Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

type Props = {
  visible: boolean;
  title: string;
  onClose: () => void;
  returnFocusRef?: FocusTargetRef;
  children: ReactNode;
};

export function PickerSheet({ visible, title, onClose, returnFocusRef, children }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(visible, returnFocusRef);

  return (
    <Modal visible={visible} transparent animationType={reduced ? "none" : "fade"} onRequestClose={onClose}>
      <View accessibilityViewIsModal style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("settingsDone")} onPress={onClose} style={styles.scrim} />
        <View style={[styles.sheet, { backgroundColor: palette.background, borderColor: palette.border, paddingBottom: Math.max(insets.bottom, 16) }]}>
          <View style={[styles.handle, { backgroundColor: palette.border }]} />
          <View style={styles.head}>
            <Text ref={titleRef} accessibilityRole="header" numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {title}
            </Text>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("settingsDone")}
              onPress={onClose}
              style={[styles.done, { backgroundColor: palette.surface, borderColor: palette.border }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.doneText, { color: palette.text }]}>
                {t("settingsDone")}
              </Text>
            </Pressable>
          </View>
          <ScrollView contentContainerStyle={styles.body} showsVerticalScrollIndicator={false}>
            {children}
          </ScrollView>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "flex-end", alignItems: "center", backgroundColor: "rgba(0, 0, 0, 0.45)" },
  scrim: { flex: 1, width: "100%", minHeight: 44 },
  sheet: { width: "100%", maxWidth: SHEET_MAX_WIDTH, maxHeight: "82%", borderTopLeftRadius: 26, borderTopRightRadius: 26, borderTopWidth: StyleSheet.hairlineWidth, paddingTop: 10 },
  handle: { width: 38, height: 4, borderRadius: 2, alignSelf: "center", marginBottom: 8 },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, paddingHorizontal: space.lg, paddingBottom: space.sm },
  title: { flex: 1, fontSize: 20, fontWeight: "800" },
  done: { minHeight: 44, paddingHorizontal: 16, borderRadius: radius.pill, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  doneText: { fontSize: font.body, fontWeight: "600" },
  body: { paddingHorizontal: space.lg, paddingTop: space.xs, paddingBottom: space.md },
});
