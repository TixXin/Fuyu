import { Alert, Linking, Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import { MOBILE_LICENSES, type LicenseEntry } from "./licenses.generated.ts";

export function LicensesModal({ visible, onClose }: { visible: boolean; onClose: () => void }) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();

  const open = (entry: LicenseEntry) => {
    if (!entry.url) return;
    void Linking.openURL(entry.url).catch(() => Alert.alert(t("settingsOpenFailed")));
  };

  return (
    <Modal visible={visible} animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={onClose}>
      <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top + space.md, paddingBottom: insets.bottom }]}>
        <View style={styles.head}>
          <Text accessibilityRole="header" numberOfLines={1} style={[styles.title, { color: palette.text }]}>
            {t("settingsLicenses")}
          </Text>
          <Pressable accessibilityRole="button" accessibilityLabel={t("dvClose")} onPress={onClose} style={[styles.close, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Text style={[styles.closeText, { color: palette.text }]}>{t("dvClose")}</Text>
          </Pressable>
        </View>
        <ScrollView contentContainerStyle={styles.body}>
          <Text style={[styles.intro, { color: palette.textMuted }]}>{t("settingsLicensesIntro")}</Text>
          <Text style={[styles.count, { color: palette.subtle }]}>{t("settingsLicensesCount", { n: MOBILE_LICENSES.length })}</Text>
          <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            {MOBILE_LICENSES.map((entry, index) => (
              <Pressable
                key={entry.name}
                accessibilityRole={entry.url ? "link" : "text"}
                accessibilityLabel={`${entry.name} ${entry.version} ${entry.license}`}
                disabled={!entry.url}
                onPress={() => open(entry)}
                style={({ pressed }) => [
                  styles.row,
                  index > 0 ? { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: palette.border } : null,
                  pressed && entry.url ? { backgroundColor: palette.fill } : null,
                ]}
              >
                <View style={styles.main}>
                  <Text style={[styles.name, { color: palette.text }]}>{entry.name}</Text>
                  <Text style={[styles.meta, { color: palette.textMuted }]}>
                    {entry.version} · {entry.license}
                  </Text>
                </View>
                {entry.url ? <Icon name="right" size={16} color={palette.subtle} /> : null}
              </Pressable>
            ))}
          </View>
        </ScrollView>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, paddingHorizontal: space.lg, paddingBottom: space.sm },
  title: { flex: 1, fontSize: 24, fontWeight: "800" },
  close: { minHeight: 44, paddingHorizontal: 16, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  closeText: { fontSize: font.body, fontWeight: "600" },
  body: { padding: space.lg, paddingTop: space.xs, gap: space.sm, paddingBottom: 32 },
  intro: { fontSize: font.caption, lineHeight: 19 },
  count: { fontSize: font.caption, fontWeight: "600", marginBottom: space.xs },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  row: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 52, paddingHorizontal: space.lg, paddingVertical: space.sm },
  main: { flex: 1, minWidth: 0, gap: 2 },
  name: { fontSize: font.body, fontWeight: "600" },
  meta: { fontSize: font.caption },
});
