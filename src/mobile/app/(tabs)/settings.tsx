import Constants from "expo-constants";
import { router } from "expo-router";
import { useState } from "react";
import { Alert, Linking, Platform, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { useQuickReplies } from "../../src/core/quickRepliesStore.ts";
import { useConnection } from "../../src/core/useConnection.ts";
import { useLangChoice } from "../../src/i18n/language.ts";
import { useLang, useText } from "../../src/i18n/useText.ts";
import type { TextKey } from "../../src/i18n/zh.ts";
import { font, space } from "../../src/theme/tokens.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { InputSheet } from "../../src/ui/InputSheet.tsx";
import { Jellyfish } from "../../src/ui/jelly/Jellyfish.tsx";
import { useJellyLook } from "../../src/ui/jelly/useJellyLook.ts";
import { Screen } from "../../src/ui/Screen.tsx";
import { useFocusTarget } from "../../src/ui/useModalFocus.ts";
import { GITHUB_ISSUES_URL, OFFICIAL_WEBSITE_URL, PRIVACY_POLICY_URL } from "../../src/ui/settings/aboutLinks.ts";
import { BiometricApprovalCard } from "../../src/ui/settings/BiometricApprovalCard.tsx";
import { ClearCacheRow } from "../../src/ui/settings/ClearCacheRow.tsx";
import { confirmUnpair } from "../../src/ui/settings/confirmUnpair.ts";
import { JELLY_LOOK_NAMES, JellyLookGrid } from "../../src/ui/settings/JellyLookGrid.tsx";
import { LanguageCard } from "../../src/ui/settings/LanguageCard.tsx";
import { LicensesModal } from "../../src/ui/settings/LicensesModal.tsx";
import { LinkModeCard } from "../../src/ui/settings/LinkModeCard.tsx";
import { PickerSheet } from "../../src/ui/settings/PickerSheet.tsx";
import { ScreenGuardRow } from "../../src/ui/settings/ScreenGuardRow.tsx";
import { SettingsHero } from "../../src/ui/settings/SettingsHero.tsx";
import { SettingsDivider, SettingsGroup, SettingsRow } from "../../src/ui/settings/SettingsRow.tsx";
import { UpdateCheckRow } from "../../src/ui/settings/UpdateCheckRow.tsx";

const MODE_LABEL: Record<string, TextKey> = {
  auto: "modeAuto",
  direct: "modeDirect",
  selfHost: "modeSelfHost",
  hosted: "modeHosted",
};

export default function SettingsScreen() {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const langChoice = useLangChoice();
  const look = useJellyLook();
  const quickReplies = useQuickReplies(lang);
  const snap = useConnection();
  const [licensesOpen, setLicensesOpen] = useState(false);
  const [modeOpen, setModeOpen] = useState(false);
  const [jellyOpen, setJellyOpen] = useState(false);
  const [langOpen, setLangOpen] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const licensesTriggerRef = useFocusTarget();
  const modeTriggerRef = useFocusTarget();
  const jellyTriggerRef = useFocusTarget();
  const langTriggerRef = useFocusTarget();

  const paired = snap.paired;
  const removing = Boolean(paired && snap.forgettingIds.includes(paired.desktop.id));
  const version = Constants.expoConfig?.version ?? "-";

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

  const modeValue = snap.demo
    ? t("demoStatusPill")
    : t(MODE_LABEL[snap.linkSettings.mode] ?? "modeAuto");

  const langValue = langChoice === "system" ? t("langSystem") : langChoice === "zh" ? "简体中文" : "English";
  const jellyValue = t(JELLY_LOOK_NAMES[look][0]);

  return (
    <Screen title={t("tabSettings")} onBack={paired?.onboarded ? undefined : () => router.navigate("/")}>
      <ScrollView contentContainerStyle={styles.content} showsVerticalScrollIndicator={false}>
        <SettingsHero snap={snap} onExitDemo={exitDemo} />

        <SettingsGroup title={t("settingsSectionDevices")}>
          {paired ? (
            <>
              <SettingsRow
                icon="laptop"
                title={t("computersManage")}
                value={String(snap.computers.length)}
                onPress={() => (snap.demo ? demoBlocked() : router.push("/computers"))}
              />
              <SettingsDivider />
            </>
          ) : null}
          <SettingsRow
            triggerRef={modeTriggerRef}
            icon="cloud"
            title={t("modeTitle")}
            value={modeValue}
            subtitle={snap.linkSettings.mode === "selfHost" && snap.linkSettings.relayUrl ? snap.linkSettings.relayUrl : undefined}
            onPress={() => (snap.demo ? demoBlocked() : setModeOpen(true))}
          />
          {paired && Platform.OS !== "web" ? (
            <>
              <SettingsDivider />
              <SettingsRow
                icon="bell"
                title={t("pushTitle")}
                subtitle={snap.demo ? t("livePreviewTitle") : t("pushEntryHint")}
                onPress={() => router.push("/notifications")}
              />
            </>
          ) : null}
          {paired ? (
            <>
              <SettingsDivider />
              <SettingsRow
                icon="edit"
                title={t("settingsPhoneName")}
                value={snap.deviceName ?? "-"}
                onPress={() => (snap.demo ? demoBlocked() : setRenameOpen(true))}
              />
            </>
          ) : null}
        </SettingsGroup>

        <SettingsGroup title={t("settingsSectionPersonalize")}>
          <BiometricApprovalCard embedded />
          <ScreenGuardRow />
          <SettingsRow
            triggerRef={jellyTriggerRef}
            lead={
              <View style={[styles.jellyLead, { backgroundColor: palette.fill }]}>
                <Jellyfish mood="idle" height={20} light={palette.scheme === "light"} still />
              </View>
            }
            title={t("settingsJelly")}
            value={jellyValue}
            onPress={() => setJellyOpen(true)}
          />
          <SettingsDivider />
          <SettingsRow
            triggerRef={langTriggerRef}
            icon="globe"
            title={t("settingsLanguage")}
            value={langValue}
            onPress={() => setLangOpen(true)}
          />
          <SettingsDivider />
          <SettingsRow
            icon="chat"
            title={t("quickReplyTitle")}
            subtitle={t("quickReplySubtitle")}
            value={t("quickReplyCount", { count: quickReplies.items.length })}
            onPress={() => router.push("/quick-replies")}
          />
        </SettingsGroup>

        <SettingsGroup title={t("settingsSectionTools")}>
          <SettingsRow
            icon="zap"
            title={t("diagTitle")}
            onPress={() => router.push("/diagnostics")}
          />
          <ClearCacheRow demo={snap.demo} />
          <SettingsDivider />
          <SettingsRow
            icon="play"
            iconTone={snap.demo ? "danger" : "default"}
            title={snap.demo ? t("demoModeExit") : t("demoModeEnter")}
            subtitle={snap.demo ? t("demoModeActiveHint") : t("demoModeEnterHint")}
            danger={snap.demo}
            onPress={snap.demo ? exitDemo : enterDemo}
          />
        </SettingsGroup>

        <SettingsGroup title={t("settingsAbout")}>
          <UpdateCheckRow demo={snap.demo} currentVersion={Constants.expoConfig?.version ?? ""} onOpenUrl={openLink} />
          <SettingsRow icon="shield" role="link" title={t("settingsPrivacy")} onPress={() => openLink(PRIVACY_POLICY_URL)} />
          <SettingsDivider />
          <SettingsRow icon="info" title={t("settingsSupport")} onPress={support} />
          <SettingsDivider />
          <SettingsRow triggerRef={licensesTriggerRef} icon="file" title={t("settingsLicenses")} onPress={() => setLicensesOpen(true)} />
        </SettingsGroup>

        {paired && !snap.demo && snap.computers.length === 1 ? (
          <SettingsGroup>
            <SettingsRow
              icon="trash"
              title={removing ? t("unpairing") : t("settingsForget")}
              danger
              disabled={removing}
              busy={removing}
              chevron={false}
              onPress={forget}
            />
          </SettingsGroup>
        ) : null}

        <Text style={[styles.foot, { color: palette.subtle }]}>
          {t("appName")} v{version} · {t("settingsFooterNote")}
        </Text>
      </ScrollView>

      <PickerSheet visible={modeOpen} title={t("modeTitle")} onClose={() => setModeOpen(false)} returnFocusRef={modeTriggerRef}>
        <LinkModeCard onPicked={() => setModeOpen(false)} />
      </PickerSheet>
      <PickerSheet visible={jellyOpen} title={t("settingsJelly")} onClose={() => setJellyOpen(false)} returnFocusRef={jellyTriggerRef}>
        <JellyLookGrid onPicked={() => setJellyOpen(false)} />
      </PickerSheet>
      <PickerSheet visible={langOpen} title={t("settingsLanguage")} onClose={() => setLangOpen(false)} returnFocusRef={langTriggerRef}>
        <LanguageCard onPicked={() => setLangOpen(false)} />
      </PickerSheet>
      <InputSheet
        visible={renameOpen}
        title={t("renameTitle")}
        hint={t("renameHint")}
        initial={snap.deviceName ?? ""}
        confirm={t("save")}
        onSubmit={(name) => {
          setRenameOpen(false);
          void connection.rename(name);
        }}
        onClose={() => setRenameOpen(false)}
      />
      <LicensesModal visible={licensesOpen} onClose={() => setLicensesOpen(false)} returnFocusRef={licensesTriggerRef} />
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, paddingBottom: 36, gap: 20 },
  jellyLead: { width: 32, height: 32, borderRadius: 10, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  foot: { fontSize: font.caption, textAlign: "center", marginTop: space.xs },
});
