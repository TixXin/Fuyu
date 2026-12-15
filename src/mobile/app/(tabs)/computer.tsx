import { router } from "expo-router";
import { Alert, Pressable, RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { relayErrorNotice } from "../../src/core/selfHost.ts";
import { BUILTINS, findSurface, isBuiltin } from "../../src/core/surfaces.ts";
import { linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ActionsTile } from "../../src/ui/computer/ActionsTile.tsx";
import { ComputerSwitcher } from "../../src/ui/computer/ComputerSwitcher.tsx";
import { resolveComputerViewState } from "../../src/ui/computer/computerState.ts";
import { MediaTile } from "../../src/ui/computer/MediaTile.tsx";
import { PluginCard } from "../../src/ui/computer/PluginCard.tsx";
import { ShelfTile } from "../../src/ui/computer/ShelfTile.tsx";
import { SystemTile } from "../../src/ui/computer/SystemTile.tsx";
import { Tile } from "../../src/ui/computer/Tile.tsx";
import { TimersTile } from "../../src/ui/computer/TimersTile.tsx";
import { TodosTile } from "../../src/ui/computer/TodosTile.tsx";
import { useSurfaces } from "../../src/ui/computer/useSurfaces.ts";
import { FONT_SCALE_CAPSULE } from "../../src/ui/fontScale.ts";
import { Icon, type IconName } from "../../src/ui/Icon.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { StateNotice } from "../../src/ui/StateNotice.tsx";

function LinkRow({ icon, label, value, onPress }: { icon: IconName; label: string; value?: string; onPress: () => void }) {
  const palette = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}
    >
      <Icon name={icon} size={18} color={palette.textMuted} />
      <Text style={[styles.rowText, { color: palette.text }]}>{label}</Text>
      {value ? <Text style={[styles.rowValue, { color: palette.textMuted }]}>{value}</Text> : null}
      <Icon name="right" size={16} color={palette.subtle} />
    </Pressable>
  );
}

export default function ComputerScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const { surfaces, about, error, timedOut, refreshing, reload, online, connecting } = useSurfaces();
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
  const relayNotice = !online && !connecting ? relayErrorNotice(snap.error) : null;
  const view = resolveComputerViewState({ online, connecting, surfaces, error, timedOut, about });
  const retry = () => void reload();
  const reconnect = () => void connection.reconnect();
  const multi = snap.computers.length > 1;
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
          title={relayNotice ? t(relayNotice.titleKey) : t("pcOfflineTitle")}
          body={relayNotice ? t(relayNotice.bodyKey) : t("pcOfflineBody")}
          action={{ label: t("stateReconnect"), onPress: reconnect }}
        />
      );
    }
    return <StateNotice kind="loading" title={t("pcLoadingTitle")} body={t("pcLoadingBody")} />;
  };

  return (
    <Screen
      title={title}
      right={
        <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <View style={[styles.dot, { backgroundColor: online ? palette.success : connecting ? palette.wait : palette.danger }]} />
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
          <View style={styles.offlineSettings}>
            <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("pcSettingsSection")}</Text>
            <LinkRow icon="laptop" label={t("computersManage")} value={String(snap.computers.length)} onPress={openComputers} />
          </View>
        </ScrollView>
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={retry} tintColor={palette.textMuted} />}>
          {!online ? (
            <StateNotice
              compact
              kind="offline"
              title={relayNotice ? t(relayNotice.titleKey) : t("pcOfflineTitle")}
              body={relayNotice ? t(relayNotice.bodyKey) : t("pcOfflineBanner")}
              action={{ label: t("stateReconnect"), onPress: reconnect }}
            />
          ) : null}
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
          <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("pcSettingsSection")}</Text>
          <View style={styles.rows}>
            <LinkRow icon="shield" label={t("pcManage")} onPress={() => router.push("/grants")} />
            <LinkRow icon="list" label={t("auditTitle")} onPress={() => router.push("/audit")} />
            <LinkRow icon="laptop" label={t("computersManage")} value={String(snap.computers.length)} onPress={openComputers} />
          </View>
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  fill: { flexGrow: 1, paddingBottom: 24 },
  body: { paddingHorizontal: 16, paddingTop: 4, paddingBottom: 32, gap: 12 },
  offlineSettings: { paddingHorizontal: 16, gap: 8, marginTop: 8 },
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: 10 },
  faded: { opacity: 0.5 },
  label: { fontSize: 13, fontWeight: "700", marginTop: 6, marginLeft: 4 },
  rows: { gap: 8 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: 52, paddingHorizontal: 16, paddingVertical: 12, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  rowText: { flex: 1, fontSize: 15, fontWeight: "600" },
  rowValue: { fontSize: 13, fontWeight: "600" },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 28, paddingHorizontal: 10, paddingVertical: 4, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, flexShrink: 1 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  pillText: { fontSize: 12, fontWeight: "700" },
  tileText: { fontSize: 14 },
});
