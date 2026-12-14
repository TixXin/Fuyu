import { useState } from "react";
import { Alert, Linking, Modal, Pressable, ScrollView, SectionList, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { INDIRECT_LICENSES, LICENSE_TEXTS, MOBILE_LICENSES, type LicenseEntry } from "./licenses.generated.ts";

export function LicensesModal({ visible, onClose, returnFocusRef }: { visible: boolean; onClose: () => void; returnFocusRef?: FocusTargetRef }) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(visible, returnFocusRef);
  const [selected, setSelected] = useState<LicenseEntry | null>(null);

  const openHome = (entry: LicenseEntry) => {
    if (!entry.url) return;
    void Linking.openURL(entry.url).catch(() => Alert.alert(t("settingsOpenFailed")));
  };
  const close = () => {
    setSelected(null);
    onClose();
  };
  const sections = [
    { key: "direct", title: t("settingsLicensesDirect", { n: MOBILE_LICENSES.length }), data: MOBILE_LICENSES },
    { key: "indirect", title: t("settingsLicensesIndirect", { n: INDIRECT_LICENSES.length }), data: INDIRECT_LICENSES },
  ];
  const body = selected ? (LICENSE_TEXTS[selected.text] ?? "") : "";

  return (
    <Modal visible={visible} animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={selected ? () => setSelected(null) : close}>
      <View accessibilityViewIsModal style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top + space.md, paddingBottom: insets.bottom }]}>
        <View style={styles.column}>
          <View style={styles.head}>
            <Text ref={titleRef} accessibilityRole="header" numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {selected ? selected.name : t("settingsLicenses")}
            </Text>
            <Pressable accessibilityRole="button" accessibilityLabel={selected ? t("licenseBack") : t("dvClose")} onPress={selected ? () => setSelected(null) : close} style={[styles.close, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.closeText, { color: palette.text }]}>{selected ? t("licenseBack") : t("dvClose")}</Text>
            </Pressable>
          </View>
          {selected ? (
            <ScrollView contentContainerStyle={styles.body}>
              <Text style={[styles.meta, { color: palette.textMuted }]}>
                {selected.version} · {selected.license}
              </Text>
              {selected.url ? (
                <Pressable accessibilityRole="link" accessibilityLabel={t("licenseHome")} onPress={() => openHome(selected)} style={[styles.home, { backgroundColor: palette.surface, borderColor: palette.border }]}>
                  <Text style={[styles.closeText, { color: palette.text }]}>{t("licenseHome")}</Text>
                  <Icon name="right" size={16} color={palette.subtle} />
                </Pressable>
              ) : null}
              {selected.notice ? (
                <>
                  <Text style={[styles.section, { color: palette.textMuted }]}>{t("licenseNotice")}</Text>
                  <Text selectable style={[styles.legal, { color: palette.text }]}>
                    {selected.notice}
                  </Text>
                </>
              ) : null}
              <Text style={[styles.section, { color: palette.textMuted }]}>{t("licenseText")}</Text>
              {body ? (
                <Text selectable style={[styles.legal, { color: palette.text }]}>
                  {body}
                </Text>
              ) : (
                <Text style={[styles.legal, { color: palette.textMuted }]}>{t("licenseNoText", { license: selected.license })}</Text>
              )}
            </ScrollView>
          ) : (
            <SectionList
              sections={sections}
              keyExtractor={(entry) => `${entry.name}@${entry.version}`}
              contentContainerStyle={styles.body}
              initialNumToRender={20}
              ListHeaderComponent={
                <View style={styles.intro}>
                  <Text style={[styles.introText, { color: palette.textMuted }]}>{t("settingsLicensesIntro")}</Text>
                  <Text style={[styles.count, { color: palette.subtle }]}>{t("settingsLicensesCount", { n: MOBILE_LICENSES.length + INDIRECT_LICENSES.length })}</Text>
                </View>
              }
              renderSectionHeader={({ section }) => (
                <Text accessibilityRole="header" style={[styles.section, styles.sectionHead, { color: palette.textMuted, backgroundColor: palette.background }]}>
                  {section.title}
                </Text>
              )}
              renderItem={({ item, index }) => (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel={`${item.name} ${item.version} ${item.license}`}
                  onPress={() => setSelected(item)}
                  style={({ pressed }) => [
                    styles.row,
                    { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border },
                    index > 0 ? null : styles.rowFirst,
                  ]}
                >
                  <View style={styles.main}>
                    <Text numberOfLines={1} style={[styles.name, { color: palette.text }]}>
                      {item.name}
                    </Text>
                    <Text style={[styles.meta, { color: palette.textMuted }]}>
                      {item.version} · {item.license}
                    </Text>
                  </View>
                  <Icon name="right" size={16} color={palette.subtle} />
                </Pressable>
              )}
            />
          )}
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: SHEET_MAX_WIDTH, alignSelf: "center" },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, paddingHorizontal: space.lg, paddingBottom: space.sm },
  title: { flex: 1, fontSize: 24, fontWeight: "800" },
  close: { minHeight: 44, paddingHorizontal: 16, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  closeText: { fontSize: font.body, fontWeight: "600" },
  body: { padding: space.lg, paddingTop: space.xs, gap: space.sm, paddingBottom: 32 },
  intro: { gap: space.sm, marginBottom: space.xs },
  introText: { fontSize: font.caption, lineHeight: 19 },
  count: { fontSize: font.caption, fontWeight: "600" },
  section: { fontSize: font.caption, fontWeight: "700", marginTop: space.md },
  sectionHead: { paddingVertical: space.sm },
  row: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 52, paddingHorizontal: space.lg, paddingVertical: space.sm, borderWidth: StyleSheet.hairlineWidth, borderTopWidth: 0 },
  rowFirst: { borderTopWidth: StyleSheet.hairlineWidth, borderTopLeftRadius: radius.md, borderTopRightRadius: radius.md },
  main: { flex: 1, minWidth: 0, gap: 2 },
  name: { fontSize: font.body, fontWeight: "600" },
  meta: { fontSize: font.caption },
  home: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", minHeight: 48, paddingHorizontal: space.lg, borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, marginTop: space.sm },
  legal: { fontSize: font.caption, lineHeight: 18 },
});
