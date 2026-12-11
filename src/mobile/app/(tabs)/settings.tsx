import Constants from "expo-constants";
import { router } from "expo-router";
import { Alert, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { font, radius, space } from "../../src/theme/tokens.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { Screen } from "../../src/ui/Screen.tsx";
import { Icon } from "../../src/ui/Icon.tsx";
import { JellyLookCard } from "../../src/ui/settings/JellyLookCard.tsx";
import { LanguageCard } from "../../src/ui/settings/LanguageCard.tsx";
import { LinkModeCard } from "../../src/ui/settings/LinkModeCard.tsx";

export default function SettingsScreen() {
  const palette = useTheme();
  const t = useText();
  const snap = useConnection();
  const paired = snap.paired;
  const statusOf = (item: { state: string; link: string | null }) => (item.state === "online" ? t("homeLinkedVia", { link: t(linkKey(item.link)) }) : item.state === "connecting" ? t("homeConnecting") : t("pairedOffline"));
  const forget = () =>
    Alert.alert(t("settingsForget"), t("settingsForgetConfirm"), [
      { text: t("cancel"), style: "cancel" },
      { text: t("settingsForget"), style: "destructive", onPress: () => void connection.forget(paired?.desktop.id) },
    ]);
  const card = [styles.card, { backgroundColor: palette.surface, borderColor: palette.border }];
  return (
    <Screen title={t("tabSettings")} onBack={paired?.onboarded ? undefined : () => router.navigate("/")}>
    <ScrollView contentContainerStyle={styles.content}>
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("settingsComputer")}</Text>
      <View style={card}>
        {paired ? (
          <>
            {snap.computers.map((computer) => (
              <View key={computer.id} style={styles.row}>
                <Text style={[styles.label, { color: palette.text }]} numberOfLines={1}>
                  {computer.paired.desktop.name || t("settingsComputer")}
                </Text>
                <Text style={{ color: palette.textMuted, fontSize: font.caption }}>{statusOf(computer)}</Text>
              </View>
            ))}
            <View style={[styles.divider, { backgroundColor: palette.border }]} />
            <View style={styles.row}>
              <Text style={[styles.label, { color: palette.text }]}>{t("settingsPhoneName")}</Text>
              <Text style={{ color: palette.textMuted, fontSize: font.body }}>{snap.deviceName ?? "-"}</Text>
            </View>
            <View style={[styles.divider, { backgroundColor: palette.border }]} />
            <Pressable accessibilityRole="button" onPress={() => router.push("/computers")} style={styles.row}>
              <Text style={[styles.label, { color: palette.text }]}>{t("computersManage")}</Text>
              <Icon name="right" size={16} color={palette.subtle} />
            </Pressable>
            {snap.computers.length === 1 ? (
              <>
                <View style={[styles.divider, { backgroundColor: palette.border }]} />
                <Pressable accessibilityRole="button" onPress={forget} style={styles.row}>
                  <Text style={[styles.label, { color: palette.danger }]}>{t("settingsForget")}</Text>
                </Pressable>
              </>
            ) : null}
          </>
        ) : (
          <Text style={{ color: palette.textMuted, fontSize: font.body }}>{t("settingsNotPaired")}</Text>
        )}
      </View>
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("modeTitle")}</Text>
      <LinkModeCard />
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("settingsJelly")}</Text>
      <JellyLookCard />
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("settingsLanguage")}</Text>
      <LanguageCard />
      <Text style={[styles.section, { color: palette.textMuted }]}>{t("settingsAbout")}</Text>
      <View style={card}>
        <View style={styles.row}>
          <Text style={[styles.label, { color: palette.text }]}>{t("settingsVersion")}</Text>
          <Text style={{ color: palette.textMuted, fontSize: font.body }}>{Constants.expoConfig?.version ?? "-"}</Text>
        </View>
        <View style={[styles.divider, { backgroundColor: palette.border }]} />
        <Pressable accessibilityRole="button" onPress={() => router.push("/diagnostics")} style={styles.row}>
          <Text style={[styles.label, { color: palette.text }]}>{t("diagTitle")}</Text>
          <Icon name="right" size={16} color={palette.subtle} />
        </Pressable>
      </View>
    </ScrollView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, gap: space.md },
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.md },
  row: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", gap: space.md },
  label: { fontSize: font.body, flexShrink: 1 },
  divider: { height: StyleSheet.hairlineWidth },
});
