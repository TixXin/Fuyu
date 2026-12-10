import { Modal, Pressable, ScrollView, Share, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import { IslandMock } from "./IslandMock.tsx";

type Props = { visible: boolean; palette: Palette; onClose: () => void };

export function PairStepsSheet({ visible, palette, onClose }: Props) {
  const t = useText();
  const insets = useSafeAreaInsets();
  const steps = [
    { title: t("step1Title"), body: t("step1Body"), share: true },
    { title: t("step2Title"), body: t("step2Body"), share: false },
    { title: t("step3Title"), body: t("step3Body"), share: false },
  ];
  const share = () => {
    Share.share({ message: t("stepsShareText") }).catch(() => undefined);
  };
  return (
    <Modal visible={visible} animationType="slide" presentationStyle="pageSheet" onRequestClose={onClose}>
      <View style={[styles.sheet, { backgroundColor: palette.group }]}>
        <View style={styles.bar}>
          <Pressable accessibilityRole="button" onPress={onClose} style={[styles.done, { backgroundColor: palette.surface }]}>
            <Text style={[styles.doneText, { color: palette.text }]}>{t("stepsDone")}</Text>
          </Pressable>
        </View>
        <ScrollView contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}>
          <Text accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
            {t("stepsTitle")}
          </Text>
          <IslandMock palette={palette} labels={{ title: t("stepsIsland"), scan: t("stepsIslandScan"), valid: t("stepsIslandValid") }} />
          <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <View style={styles.list}>
              <View style={[styles.rail, { backgroundColor: palette.border }]} />
              {steps.map((step, index) => (
                <View key={step.title} style={styles.step}>
                  <View style={[styles.num, index === 0 ? { backgroundColor: palette.ink, borderColor: palette.ink } : { backgroundColor: palette.fill, borderColor: palette.border }]}>
                    <Text style={[styles.numText, { color: index === 0 ? palette.onInk : palette.text }]}>{index + 1}</Text>
                  </View>
                  <View style={styles.stepBody}>
                    <View style={styles.stepHead}>
                      <Text style={[styles.stepTitle, { color: palette.text }]}>{step.title}</Text>
                      {step.share ? (
                        <Pressable accessibilityRole="button" onPress={share} style={[styles.link, { backgroundColor: palette.fill }]}>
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
    </Modal>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1 },
  bar: { flexDirection: "row", justifyContent: "flex-end", paddingHorizontal: 16, paddingTop: 14 },
  done: { height: 40, paddingHorizontal: 18, borderRadius: 20, alignItems: "center", justifyContent: "center" },
  doneText: { fontSize: 16, fontWeight: "600" },
  content: { paddingHorizontal: 16, gap: 14 },
  title: { fontSize: 30, fontWeight: "800", letterSpacing: -0.6, marginTop: 4, marginBottom: 4, paddingHorizontal: 4 },
  card: { borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  list: { paddingHorizontal: 18, paddingTop: 18, paddingBottom: 16, gap: 18 },
  rail: { position: "absolute", left: 31.5, top: 44, bottom: 44, width: 1.5 },
  step: { flexDirection: "row", alignItems: "flex-start", gap: 14 },
  num: { width: 28, height: 28, borderRadius: 14, borderWidth: 1, alignItems: "center", justifyContent: "center" },
  numText: { fontSize: 13, fontWeight: "700" },
  stepBody: { flex: 1, minWidth: 0 },
  stepHead: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  stepTitle: { flexShrink: 1, fontSize: 15.5, fontWeight: "700" },
  stepText: { fontSize: 13, lineHeight: 18, marginTop: 2 },
  link: { flexDirection: "row", alignItems: "center", gap: 4, height: 26, paddingHorizontal: 9, borderRadius: 13 },
  linkText: { fontSize: 11.5, fontWeight: "600" },
  trust: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 18, paddingVertical: 11, borderTopWidth: StyleSheet.hairlineWidth },
  trustText: { flex: 1, fontSize: 12, fontWeight: "500" },
});
