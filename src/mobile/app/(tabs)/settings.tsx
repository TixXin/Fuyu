import Constants from "expo-constants";
import { ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../src/i18n/useText.ts";
import { font, radius, space } from "../../src/theme/tokens.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { SelfCheckCard } from "../../src/ui/SelfCheckCard.tsx";

export default function SettingsScreen() {
  const palette = useTheme();
  const t = useText();
  return (
    <ScrollView contentContainerStyle={styles.content}>
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("settingsAbout")}</Text>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Text style={[styles.label, { color: palette.text }]}>{t("settingsVersion")}</Text>
        <Text style={{ color: palette.textMuted, fontSize: font.body }}>{Constants.expoConfig?.version ?? "-"}</Text>
      </View>
      <SelfCheckCard />
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, gap: space.md },
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, flexDirection: "row", justifyContent: "space-between" },
  label: { fontSize: font.body },
});
