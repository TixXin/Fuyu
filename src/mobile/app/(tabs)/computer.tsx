import { useState } from "react";
import { router } from "expo-router";
import { Alert, RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { offlineNotice } from "../../src/core/offlineNotice.ts";
import { BUILTINS, findSurface, isBuiltin } from "../../src/core/surfaces.ts";
import { linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ActionsTile } from "../../src/ui/computer/ActionsTile.tsx";
import { ComputerSwitcher } from "../../src/ui/computer/ComputerSwitcher.tsx";
import { resolveComputerViewState } from "../../src/ui/computer/computerState.ts";
import { KeepAwakeBadge } from "../../src/ui/computer/KeepAwakeBadge.tsx";
import { WakeComputerCard } from "../../src/ui/computer/WakeComputerCard.tsx";
import { MediaTile } from "../../src/ui/computer/MediaTile.tsx";
import { PluginCard } from "../../src/ui/computer/PluginCard.tsx";
import { ShelfTile } from "../../src/ui/computer/ShelfTile.tsx";
import { SystemTile } from "../../src/ui/computer/SystemTile.tsx";
import { Tile } from "../../src/ui/computer/Tile.tsx";
import { TimersTile } from "../../src/ui/computer/TimersTile.tsx";
import { TodosTile } from "../../src/ui/computer/TodosTile.tsx";
import { useSurfaces } from "../../src/ui/computer/useSurfaces.ts";
import { FONT_SCALE_CAPSULE } from "../../src/ui/fontScale.ts";
import { PulseDot } from "../../src/ui/PulseDot.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { SettingsDivider, SettingsGroup, SettingsRow } from "../../src/ui/settings/SettingsRow.tsx";
import { SkeletonCards } from "../../src/ui/SkeletonCards.tsx";
import { StateNotice } from "../../src/ui/StateNotice.tsx";
import { UsageTile } from "../../src/ui/usage/UsageTile.tsx";

export default function ComputerScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const { surfaces, about, keepAwakeActive, error, timedOut, refreshing, reload, online, connecting } = useSurfaces();
  const find = (key: keyof typeof BUILTINS) => findSurface(surfaces, BUILTINS[key]);
  const [media, system, timers, files, actions, desktop] = (["media", "system", "timers", "files", "actions", "desktop"] as const).map(find);
  const plugins = (surfaces ?? []).filter((item) => !isBuiltin(item.plugin));
  const link = online
    ? snap.latencyMs != null
      ? `${t(linkKey(snap.link))} · ${snap.latencyMs} ms`
      : t(linkKey(snap.link))
    : connecting
      ? t("homeConnecting")
      : t("pairedOffline");
  const problemNotice = !online && !connecting ? offlineNotice(snap.error) : null;
  const view = resolveComputerViewState({ online, connecting, surfaces, error, timedOut, about });
  const [usageRefreshToken, setUsageRefreshToken] = useState(0);
  const retry = () => {
    setUsageRefreshToken((count) => count + 1);
    void reload();
  };
  const reconnect = () => void connection.reconnect();
  const multi = snap.computers.length > 1;
  const desktopId = snap.paired?.desktop.id ?? null;
  const title = multi ? t("tabComputer") : snap.paired?.desktop.name || t("tabComputer");
  const openComputers = () => {
    if (snap.demo) {
      Alert.alert(t("demoModeTitle"), t("demoNotAvailable"));
      return;
    }
    router.push("/computers");
  };

  const renderNonReady = () => {
    if (view.kind === "outdated") {
      return (
        <StateNotice
          kind="outdated"
          title={t("pcOutdatedTitle")}
          body={t("pcOutdatedBody")}
          action={{ label: t("stateCheckAgain"), onPress: retry, busy: refreshing }}
        />
      );
    }
    if (view.kind === "error") {
      return (
        <StateNotice
          kind="error"
          title={t("pcErrorTitle")}
          body={view.timedOut ? t("pcTimeoutBody") : t("pcErrorBody")}
          action={{ label: t("stateRetry"), onPress: retry, busy: refreshing }}
        />
      );
    }
    if (view.kind === "connecting") {
      return <StateNotice kind="loading" title={t("pcConnectingTitle")} body={t("pcConnectingBody")} />;
    }
    if (view.kind === "offline") {
      return (
        <StateNotice
          kind="offline"
          title={problemNotice ? t(problemNotice.titleKey) : t("pcOfflineTitle")}
          body={problemNotice ? t(problemNotice.bodyKey) : t("pcOfflineSleepBody")}
          action={{ label: t("stateReconnect"), onPress: reconnect }}
        />
      );
    }
    return (
      <View style={styles.skeletonWrap}>
        <SkeletonCards count={4} />
      </View>
    );
  };

  return (
    <Screen
      title={title}
      right={
        <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <PulseDot color={online ? palette.success : connecting ? palette.wait : palette.danger} size={6} active={online} />
          <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.pillText, { color: palette.textMuted }]}>
            {link}
          </Text>
        </View>
      }
    >
      <ComputerSwitcher />
      {view.kind !== "ready" ? (
        <ScrollView contentContainerStyle={styles.fill} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={retry} tintColor={palette.textMuted} />}>
          {renderNonReady()}
          {view.kind === "offline" ? (
            <View style={styles.offlineWake}>
              <WakeComputerCard
                paired={snap.paired}
                network={snap.network}
                online={online}
                connecting={connecting}
                demo={snap.demo}
                onReconnect={reconnect}
              />
            </View>
          ) : null}
          {desktopId ? (
            <View style={styles.offlineUsage}>
              <UsageTile palette={palette} online={false} about={about} desktopId={desktopId} />
            </View>
          ) : null}
          <View style={styles.offlineSettings}>
            <SettingsGroup title={t("pcSettingsSection")}>
              <SettingsRow icon="laptop" title={t("computersManage")} value={String(snap.computers.length)} onPress={openComputers} />
            </SettingsGroup>
          </View>
        </ScrollView>
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={retry} tintColor={palette.textMuted} />}>
          {!online ? (
            <>
              <StateNotice
                compact
                kind="offline"
                title={problemNotice ? t(problemNotice.titleKey) : t("pcOfflineTitle")}
                body={problemNotice ? t(problemNotice.bodyKey) : t("pcOfflineSleepBanner")}
                action={{ label: t("stateReconnect"), onPress: reconnect }}
              />
              <WakeComputerCard
                paired={snap.paired}
                network={snap.network}
                online={online}
                connecting={connecting}
                demo={snap.demo}
                onReconnect={reconnect}
              />
            </>
          ) : null}
          {online && keepAwakeActive ? <KeepAwakeBadge palette={palette} /> : null}
          {view.refreshError ? (
            <StateNotice
              compact
              kind="error"
              title={t("pcErrorTitle")}
              body={view.refreshError === "timeout" ? t("pcTimeoutBody") : t("pcErrorBody")}
              action={{ label: t("stateRetry"), onPress: retry, busy: refreshing }}
            />
          ) : null}
          {view.partialOld ? (
            <StateNotice
              compact
              kind="outdated"
              title={t("pcOutdatedTitle")}
              body={t("pcOldBridge")}
              action={{ label: t("stateCheckAgain"), onPress: retry, busy: refreshing }}
            />
          ) : null}
          {view.allBlocked ? (
            <StateNotice
              compact
              kind="no-permission"
              title={t("pcAllBlockedTitle")}
              body={t("pcAllBlockedBody")}
            />
          ) : null}
          {view.empty ? (
            <StateNotice
              compact
              kind="empty"
              icon="box"
              title={t("pcEmptyTitle")}
              body={t("pcEmptyBody")}
              action={{ label: t("stateRefresh"), onPress: retry, tone: "secondary", busy: refreshing }}
            />
          ) : null}
          <UsageTile palette={palette} online={online} about={about} desktopId={desktopId} refreshToken={usageRefreshToken} />
          <View style={[styles.grid, !online && styles.faded]} pointerEvents={online ? "auto" : "none"}>
            <TodosTile palette={palette} online={online} />
            {media ? <MediaTile info={media} palette={palette} /> : null}
            {system ? <SystemTile info={system} palette={palette} /> : null}
            {timers ? <TimersTile info={timers} palette={palette} /> : null}
            {files ? <ShelfTile info={files} palette={palette} /> : null}
            {actions ? <ActionsTile info={actions} palette={palette} /> : null}
            {desktop ? (
              <Tile icon="monitor" title={t("dvTitle")} palette={palette} wide off={!desktop.allowed.control} onPress={() => router.push("/desktop")}>
                <Text style={[styles.tileText, { color: palette.textMuted }]}>{t("dvTileBody")}</Text>
              </Tile>
            ) : null}
          </View>
          {plugins.length ? (
            <>
              <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("pcPlugins")}</Text>
              <View style={[styles.grid, !online && styles.faded]} pointerEvents={online ? "auto" : "none"}>
                {plugins.map((info) => (
                  <PluginCard key={`${info.plugin}/${info.surface}`} info={info} palette={palette} />
                ))}
              </View>
            </>
          ) : null}
          <View style={styles.settingsWrap}>
            <SettingsGroup title={t("pcSettingsSection")}>
              <SettingsRow icon="shield" title={t("pcManage")} onPress={() => router.push("/grants")} />
              <SettingsDivider />
              <SettingsRow icon="list" title={t("auditTitle")} onPress={() => router.push("/audit")} />
              <SettingsDivider />
              <SettingsRow icon="laptop" title={t("computersManage")} value={String(snap.computers.length)} onPress={openComputers} />
            </SettingsGroup>
          </View>
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  fill: { flexGrow: 1, paddingBottom: 24 },
  body: { paddingHorizontal: 16, paddingTop: 4, paddingBottom: 32, gap: 12 },
  skeletonWrap: { paddingHorizontal: 16 },
  offlineUsage: { paddingHorizontal: 16, marginTop: 8 },
  offlineWake: { paddingHorizontal: 16, marginBottom: 8 },
  offlineSettings: { paddingHorizontal: 16, marginTop: 8 },
  settingsWrap: { marginTop: 6 },
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: 10 },
  faded: { opacity: 0.5 },
  label: { fontSize: 13, fontWeight: "700", marginTop: 6, marginLeft: 4 },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 28, paddingHorizontal: 10, paddingVertical: 4, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, flexShrink: 1 },
  pillText: { fontSize: 12, fontWeight: "700" },
  tileText: { fontSize: 14 },
});
