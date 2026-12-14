import Constants from "expo-constants";
import { router } from "expo-router";
import { useState } from "react";
import { Alert, Linking, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useLang, useText } from "../../src/i18n/useText.ts";
import { font, radius, space } from "../../src/theme/tokens.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { Icon } from "../../src/ui/Icon.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { useFocusTarget } from "../../src/ui/useModalFocus.ts";
import { GITHUB_ISSUES_URL, OFFICIAL_WEBSITE_URL, PRIVACY_POLICY_URL } from "../../src/ui/settings/aboutLinks.ts";
import { BiometricApprovalCard } from "../../src/ui/settings/BiometricApprovalCard.tsx";
import { confirmUnpair } from "../../src/ui/settings/confirmUnpair.ts";
import { JellyLookCard } from "../../src/ui/settings/JellyLookCard.tsx";
import { LanguageCard } from "../../src/ui/settings/LanguageCard.tsx";
import { LicensesModal } from "../../src/ui/settings/LicensesModal.tsx";
import { LinkModeCard } from "../../src/ui/settings/LinkModeCard.tsx";
import { UpdateCheckRow } from "../../src/ui/settings/UpdateCheckRow.tsx";

export default function SettingsScreen() {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const snap = useConnection();
  const [licensesOpen, setLicensesOpen] = useState(false);
  const licensesTriggerRef = useFocusTarget();
  const paired = snap.paired;
  const removing = Boolean(paired && snap.forgettingIds.includes(paired.desktop.id));
  const statusOf = (item: { state: string; link: string | null }) =>
    snap.demo ? t("demoStatusPill") : item.state === "online" ? t("homeLinkedVia", { link: t(linkKey(item.link)) }) : item.state === "connecting" ? t("homeConnecting") : t("pairedOffline");

  const openLink = (url: string) => {
    void Linking.openURL(url).catch(() => Alert.alert(t("settingsOpenFailed")));
  };

  const enterDemo = () => {
    connection.enterDemo(lang);
    router.replace("/");
  };

  const exitDemo = () => {
    connection.exitDemo();
    router.replace("/");
  };

  const demoBlocked = () => Alert.alert(t("demoModeTitle"), t("demoNotAvailable"));

  const forget = () => {
    if (!paired) return;
    const current = snap.computers.find((item) => item.id === paired.desktop.id);
    confirmUnpair(t, { id: paired.desktop.id, title: t("settingsForget"), online: current?.state === "online" });
  };

  const support = () => {
    Alert.alert(t("settingsSupport"), t("settingsSupportBody"), [
      { text: t("settingsSupportGithub"), onPress: () => openLink(GITHUB_ISSUES_URL) },
      { text: t("settingsSupportWebsite"), onPress: () => openLink(OFFICIAL_WEBSITE_URL) },
      { text: t("cancel"), style: "cancel" },
    ]);
  };

  const card = [styles.card, { backgroundColor: palette.surface, borderColor: palette.border }];
  return (
    <Screen title={t("tabSettings")} onBack={paired?.onboarded ? undefined : () => router.navigate("/")}>
      <ScrollView contentContainerStyle={styles.content}>
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("settingsComputer")}</Text>
        <View style={card}>
          {paired ? (
            <>
              {snap.computers.map((computer, index) => (
                <View key={computer.id}>
                  {index > 0 ? <View style={[styles.divider, { backgroundColor: palette.border }]} /> : null}
                  <View style={styles.infoRow}>
                    <Text style={[styles.label, { color: palette.text }]} numberOfLines={1}>
                      {computer.paired.desktop.name || t("settingsComputer")}
                    </Text>
                    <Text style={[styles.meta, { color: palette.textMuted }]}>{statusOf(computer)}</Text>
                  </View>
                </View>
              ))}
              <View style={[styles.divider, { backgroundColor: palette.border }]} />
              <View style={styles.infoRow}>
                <Text style={[styles.label, { color: palette.text }]}>{t("settingsPhoneName")}</Text>
                <Text style={[styles.value, { color: palette.textMuted }]}>{snap.deviceName ?? "-"}</Text>
              </View>
              <View style={[styles.divider, { backgroundColor: palette.border }]} />
              <Pressable accessibilityRole="button" accessibilityLabel={t("computersManage")} onPress={() => (snap.demo ? demoBlocked() : router.push("/computers"))} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
                <Text style={[styles.label, { color: palette.text }]}>{t("computersManage")}</Text>
                <Icon name="right" size={16} color={palette.subtle} />
              </Pressable>
              {Platform.OS !== "web" ? (
                <>
                  <View style={[styles.divider, { backgroundColor: palette.border }]} />
                  <Pressable accessibilityRole="button" accessibilityLabel={t("pushTitle")} onPress={() => (snap.demo ? demoBlocked() : router.push("/notifications"))} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
                    <View style={styles.entryMain}>
                      <Text style={[styles.label, { color: palette.text }]}>{t("pushTitle")}</Text>
                      <Text numberOfLines={2} style={{ color: palette.textMuted, fontSize: font.caption }}>
                        {snap.demo ? t("demoNotAvailable") : t("pushEntryHint")}
                      </Text>
                    </View>
                    <Icon name="right" size={16} color={palette.subtle} />
                  </Pressable>
                </>
              ) : null}
              {!snap.demo && snap.computers.length === 1 ? (
                <>
                  <View style={[styles.divider, { backgroundColor: palette.border }]} />
                  <Pressable accessibilityRole="button" accessibilityLabel={removing ? t("unpairing") : t("settingsForget")} accessibilityState={{ disabled: removing, busy: removing }} disabled={removing} onPress={forget} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
                    <Text style={[styles.label, { color: removing ? palette.textMuted : palette.danger }]}>{removing ? t("unpairing") : t("settingsForget")}</Text>
                  </Pressable>
                </>
              ) : null}
            </>
          ) : (
            <View style={styles.infoRow}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("settingsNotPaired")}</Text>
            </View>
          )}
        </View>
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("demoModeTitle")}</Text>
        <View style={card}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={snap.demo ? t("demoModeExit") : t("demoModeEnter")}
            onPress={snap.demo ? exitDemo : enterDemo}
            style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}
          >
            <View style={styles.entryMain}>
              <Text style={[styles.label, { color: snap.demo ? palette.danger : palette.text }]}>{snap.demo ? t("demoModeExit") : t("demoModeEnter")}</Text>
              <Text numberOfLines={2} style={{ color: palette.textMuted, fontSize: font.caption }}>
                {snap.demo ? t("demoModeActiveHint") : t("demoModeEnterHint")}
              </Text>
            </View>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
        </View>
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("modeTitle")}</Text>
        {snap.demo ? (
          <View style={card}>
            <View style={styles.infoRow}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("demoNotAvailable")}</Text>
            </View>
          </View>
        ) : (
          <LinkModeCard />
        )}
        <BiometricApprovalCard />
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("settingsJelly")}</Text>
        <JellyLookCard />
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("settingsLanguage")}</Text>
        <LanguageCard />
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("settingsAbout")}</Text>
        <View style={card}>
          <View style={styles.infoRow}>
            <Text style={[styles.label, { color: palette.text }]}>{t("settingsVersion")}</Text>
            <Text style={[styles.value, { color: palette.textMuted }]}>{Constants.expoConfig?.version ?? "-"}</Text>
          </View>
          <UpdateCheckRow demo={snap.demo} currentVersion={Constants.expoConfig?.version ?? ""} onOpenUrl={openLink} />
          <View style={[styles.divider, { backgroundColor: palette.border }]} />
          <Pressable accessibilityRole="button" accessibilityLabel={t("diagTitle")} onPress={() => router.push("/diagnostics")} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
            <Text style={[styles.label, { color: palette.text }]}>{t("diagTitle")}</Text>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
          <View style={[styles.divider, { backgroundColor: palette.border }]} />
          <Pressable accessibilityRole="link" accessibilityLabel={t("settingsPrivacy")} onPress={() => openLink(PRIVACY_POLICY_URL)} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
            <Text style={[styles.label, { color: palette.text }]}>{t("settingsPrivacy")}</Text>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
          <View style={[styles.divider, { backgroundColor: palette.border }]} />
          <Pressable accessibilityRole="button" accessibilityLabel={t("settingsSupport")} onPress={support} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
            <Text style={[styles.label, { color: palette.text }]}>{t("settingsSupport")}</Text>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
          <View style={[styles.divider, { backgroundColor: palette.border }]} />
          <Pressable ref={licensesTriggerRef} accessibilityRole="button" accessibilityLabel={t("settingsLicenses")} onPress={() => setLicensesOpen(true)} style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}>
            <Text style={[styles.label, { color: palette.text }]}>{t("settingsLicenses")}</Text>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
        </View>
        <Text style={[styles.foot, { color: palette.subtle }]}>{t("settingsFooterNote")}</Text>
      </ScrollView>
      <LicensesModal visible={licensesOpen} onClose={() => setLicensesOpen(false)} returnFocusRef={licensesTriggerRef} />
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, paddingBottom: 32, gap: space.md },
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  infoRow: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: space.sm, minHeight: 48, paddingHorizontal: space.lg, paddingVertical: space.md },
  actionRow: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", gap: space.md, minHeight: 50, paddingHorizontal: space.lg, paddingVertical: space.md },
  label: { fontSize: font.body, flexShrink: 1 },
  meta: { fontSize: font.caption, flexShrink: 1, textAlign: "right" },
  value: { fontSize: font.body, flexShrink: 1, textAlign: "right" },
  entryMain: { flex: 1, minWidth: 0 },
  divider: { height: StyleSheet.hairlineWidth, marginLeft: space.lg },
  foot: { fontSize: font.caption, textAlign: "center", marginTop: space.xs },
});
