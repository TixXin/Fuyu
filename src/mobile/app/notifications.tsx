import { router } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, AppState, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { pushController } from "../src/push/index.ts";
import { notificationsActive } from "../src/push/notifyState.ts";
import { DEFAULT_LIVE_PREFS, livePrefsOf, mutedSessionsOf, switchesOf, type LiveActivityPrefs } from "../src/push/prefs.ts";
import { usePushState } from "../src/push/usePushState.ts";
import { font, radius, space } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { EmptyState } from "../src/ui/EmptyState.tsx";
import { Screen } from "../src/ui/Screen.tsx";
import { ComputerPushCard } from "../src/ui/notifications/ComputerPushCard.tsx";
import { LiveActivityCard } from "../src/ui/notifications/LiveActivityCard.tsx";
import { SwitchRow } from "../src/ui/notifications/SwitchRow.tsx";

export default function NotificationsScreen() {
  const palette = useTheme();
  const t = useText();
  const state = usePushState();
  const snap = useConnection();
  const enabled = notificationsActive(state.prefs, state.permission);
  const denied = state.permission === "denied";
  const [demoLive, setDemoLive] = useState<LiveActivityPrefs>(DEFAULT_LIVE_PREFS);

  useEffect(() => {
    if (snap.demo) return undefined;
    void pushController.refreshPermission();
    void pushController.refreshStatuses();
    const subscription = AppState.addEventListener("change", (next) => {
      if (next === "active") {
        void pushController.refreshPermission();
        void pushController.refreshStatuses();
      }
    });
    return () => subscription.remove();
  }, [snap.demo]);

  const card = [styles.card, { backgroundColor: palette.surface, borderColor: palette.border }];
  const note = (text: string) => <Text style={{ color: palette.textMuted, fontSize: font.caption, lineHeight: 17 }}>{text}</Text>;

  return (
    <Screen title={t("pushTitle")} onBack={() => router.back()}>
      <ScrollView contentContainerStyle={styles.content}>
        {!state.supported && !snap.demo ? (
          <EmptyState message={t("pushWebOnly")} />
        ) : (
          <>
            {snap.demo ? (
              <View style={card}>
                {note(t(Platform.OS === "android" ? "livePreviewDemoNoteAndroid" : "livePreviewDemoNote"))}
              </View>
            ) : (
              <>
                <View style={card}>
                  <SwitchRow title={t("pushMasterTitle")} hint={t("pushMasterHint")} value={enabled} onChange={(on) => void (on ? pushController.enable() : pushController.disable())} />
                  {Platform.OS === "ios" ? (
                    <>
                      <SwitchRow title={t("pushHideTitle")} hint={t("pushHideHint")} value={state.prefs.hideBody} onChange={(on) => void pushController.setHideBody(on).then((saved) => (saved ? undefined : Alert.alert(t("pushHideTitle"), t("pushHideFailed"))))} />
                      {note(t("pushLockPreviewIos"))}
                    </>
                  ) : null}
                  {denied ? (
                    <>
                      {note(t("pushDenied"))}
                      <Pressable accessibilityLabel={t("pushOpenSettings")} accessibilityRole="button" onPress={() => void pushController.openSettings()} style={[styles.button, { backgroundColor: palette.ink }]}>
                        <Text style={{ color: palette.onInk, fontSize: font.body, fontWeight: "600" }}>{t("pushOpenSettings")}</Text>
                      </Pressable>
                    </>
                  ) : null}
                  {enabled && state.token === "none" ? note(t(state.keepAliveAvailable ? "pushNoTokenAndroid" : "pushNoToken")) : null}
                </View>
                <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("pushComputers")}</Text>
                {snap.computers.length ? (
                  snap.computers.map((computer) => (
                    <ComputerPushCard
                      key={computer.id}
                      name={computer.paired.desktop.name || t("settingsComputer")}
                      enabled={enabled && state.token !== "none"}
                      status={state.statuses[computer.id]}
                      switches={switchesOf(state.prefs, computer.id)}
                      mutedCount={mutedSessionsOf(state.prefs, computer.id).length}
                      onKind={(kind, on) => void pushController.setKind(computer.id, kind, on)}
                      onRetry={() => void pushController.retry(computer.id)}
                      onClearMuted={() => void pushController.clearMutedSessions(computer.id)}
                    />
                  ))
                ) : (
                  note(t("pushNoComputers"))
                )}
              </>
            )}

            <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t(Platform.OS === "android" ? "liveSectionTitleAndroid" : "liveSectionTitle")}</Text>
            {note(t(Platform.OS === "android" ? "liveSectionHintAndroid" : "liveSectionHint"))}
            {snap.computers.length ? (
              snap.computers.map((computer) => (
                <LiveActivityCard
                  key={`live-${computer.id}`}
                  desktopName={computer.paired.desktop.name || t("settingsComputer")}
                  prefs={snap.demo ? demoLive : livePrefsOf(state.prefs, computer.id)}
                  onToggle={(on) => (snap.demo ? setDemoLive((prev) => ({ ...prev, enabled: on })) : void pushController.setLive(computer.id, { enabled: on }))}
                  onLevel={(level) => (snap.demo ? setDemoLive((prev) => ({ ...prev, level })) : void pushController.setLive(computer.id, { level }))}
                  onOpenSettings={() => void pushController.openSettings()}
                />
              ))
            ) : (
              note(t("pushNoComputers"))
            )}

            {!snap.demo && state.keepAliveAvailable ? (
              <View style={card}>
                <SwitchRow title={t("pushKeepTitle")} hint={t("pushKeepHint")} value={state.prefs.keepAlive} onChange={(on) => void pushController.setKeepAlive(on)} />
                {state.keepAliveRunning ? note(t("pushKeepRunning")) : null}
              </View>
            ) : null}
          </>
        )}
      </ScrollView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, gap: space.md },
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.md },
  button: { minHeight: 44, borderRadius: radius.pill, alignItems: "center", justifyContent: "center", paddingHorizontal: space.xl, alignSelf: "flex-start" },
});
