import { Modal, Pressable, ScrollView, Share, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_BADGE, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { IslandMock } from "./IslandMock.tsx";

type Props = { visible: boolean; palette: Palette; onClose: () => void; returnFocusRef?: FocusTargetRef };

export function PairStepsSheet({ visible, palette, onClose, returnFocusRef }: Props) {
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(visible, returnFocusRef);
  const steps = [
    { title: t("pairStep1Title"), body: t("pairStep1Body"), share: true },
    { title: t("pairStep2Title"), body: t("pairStep2Body"), share: false },
    { title: t("pairStep3Title"), body: t("pairStep3Body"), share: false },
    { title: t("pairStep4Title"), body: t("pairStep4Body"), share: false },
  ];
  const share = () => {
    Share.share({ message: t("pairShareText") }).catch(() => undefined);
  };
  return (
    <Modal visible={visible} animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={onClose}>
      <View accessibilityViewIsModal style={[styles.sheet, { backgroundColor: palette.group }]}>
        <View style={styles.column}>
          <View style={styles.bar}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("stepsDone")}
              onPress={onClose}
              style={({ pressed }) => [styles.done, { backgroundColor: pressed ? palette.fill : palette.surface }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.doneText, { color: palette.text }]}>{t("stepsDone")}</Text>
            </Pressable>
          </View>
          <ScrollView contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}>
            <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {t("stepsTitle")}
            </Text>
            <IslandMock palette={palette} labels={{ title: t("stepsIsland"), scan: t("stepsIslandScan"), valid: t("stepsIslandValid") }} />
            <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <View style={styles.list}>
                <View style={[styles.rail, { backgroundColor: palette.border }]} />
                {steps.map((step, index) => (
                  <View key={step.title} style={styles.step}>
                    <View style={[styles.num, index === 0 ? { backgroundColor: palette.ink, borderColor: palette.ink } : { backgroundColor: palette.fill, borderColor: palette.border }]}>
                      <Text maxFontSizeMultiplier={FONT_SCALE_BADGE} style={[styles.numText, { color: index === 0 ? palette.onInk : palette.text }]}>{index + 1}</Text>
                    </View>
                    <View style={styles.stepBody}>
                      <View style={styles.stepHead}>
                        <Text style={[styles.stepTitle, { color: palette.text }]}>{step.title}</Text>
                        {step.share ? (
                          <Pressable
                            accessibilityRole="button"
                            accessibilityLabel={t("step1Link")}
                            onPress={share}
                            style={({ pressed }) => [styles.link, { backgroundColor: pressed ? palette.border : palette.fill }]}
                          >
                            <Icon name="share" size={14} color={palette.text} />
                            <Text style={[styles.linkText, { color: palette.text }]}>{t("step1Link")}</Text>
                          </Pressable>
                        ) : null}
                      </View>
                      <Text style={[styles.stepText, { color: palette.textMuted }]}>{step.body}</Text>
                    </View>
                  </View>
                ))}
              </View>
              <View style={[styles.trust, { backgroundColor: palette.group, borderTopColor: palette.border }]}>
                <Icon name="lock" size={14} color={palette.textMuted} />
                <Text style={[styles.trustText, { color: palette.textMuted }]}>{t("stepsTrust")}</Text>
              </View>
            </View>
          </ScrollView>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: SHEET_MAX_WIDTH, alignSelf: "center" },
  bar: { flexDirection: "row", justifyContent: "flex-end", paddingHorizontal: 16, paddingTop: 14 },
  done: { minHeight: 44, paddingHorizontal: 18, paddingVertical: 10, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  doneText: { fontSize: 16, fontWeight: "600" },
  content: { paddingHorizontal: 16, gap: 14 },
  title: { fontSize: 30, fontWeight: "800", letterSpacing: -0.6, marginTop: 4, marginBottom: 4, paddingHorizontal: 4 },
  card: { borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  list: { paddingHorizontal: 18, paddingTop: 18, paddingBottom: 16, gap: 18 },
  rail: { position: "absolute", left: 32.25, top: 44, bottom: 44, width: 1.5 },
  step: { flexDirection: "row", alignItems: "flex-start", gap: 14 },
  num: { minWidth: 30, minHeight: 30, paddingHorizontal: 6, borderRadius: 15, borderWidth: 1, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  numText: { fontSize: 13, fontWeight: "700" },
  stepBody: { flex: 1, minWidth: 0 },
  stepHead: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 8 },
  stepTitle: { flexShrink: 1, fontSize: 15.5, fontWeight: "700" },
  stepText: { fontSize: 13.5, lineHeight: 19, marginTop: 3 },
  link: { flexDirection: "row", alignItems: "center", gap: 5, minHeight: 44, paddingHorizontal: 12, paddingVertical: 8, borderRadius: 22 },
  linkText: { fontSize: 13, fontWeight: "600" },
  trust: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 18, paddingVertical: 11, borderTopWidth: StyleSheet.hairlineWidth },
  trustText: { flex: 1, fontSize: 12.5, fontWeight: "500" },
});
