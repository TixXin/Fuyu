import { router } from "expo-router";
import { Pressable, RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { BUILTINS, findSurface, isBuiltin } from "../src/core/surfaces.ts";
import { linkKey } from "../src/core/useConnection.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { ActionsTile } from "../src/ui/computer/ActionsTile.tsx";
import { ClipTile } from "../src/ui/computer/ClipTile.tsx";
import { MediaTile } from "../src/ui/computer/MediaTile.tsx";
import { PluginCard } from "../src/ui/computer/PluginCard.tsx";
import { ShelfTile } from "../src/ui/computer/ShelfTile.tsx";
import { SystemTile } from "../src/ui/computer/SystemTile.tsx";
import { Tile } from "../src/ui/computer/Tile.tsx";
import { TimersTile } from "../src/ui/computer/TimersTile.tsx";
import { useSurfaces } from "../src/ui/computer/useSurfaces.ts";
import { EmptyState } from "../src/ui/EmptyState.tsx";
import { Icon, type IconName } from "../src/ui/Icon.tsx";
import { Screen } from "../src/ui/Screen.tsx";

function LinkRow({ icon, label, onPress }: { icon: IconName; label: string; onPress: () => void }) {
  const palette = useTheme();
  return (
    <Pressable accessibilityRole="button" onPress={onPress} style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}>
      <Icon name={icon} size={18} color={palette.textMuted} />
      <Text style={[styles.rowText, { color: palette.text }]}>{label}</Text>
      <Icon name="right" size={16} color={palette.subtle} />
    </Pressable>
  );
}

export default function ComputerScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const { surfaces, refreshing, reload, online } = useSurfaces();
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  const find = (key: keyof typeof BUILTINS) => findSurface(surfaces, BUILTINS[key]);
  const [clip, media, system, timers, files, actions, desktop] = (["clipboard", "media", "system", "timers", "files", "actions", "desktop"] as const).map(find);
  const plugins = (surfaces ?? []).filter((item) => !isBuiltin(item.plugin));
  const old = surfaces !== null && !media;
  const link = online ? t(linkKey(snap.link)) : t("pairedOffline");
  return (
    <Screen
      title={snap.paired?.desktop.name || t("settingsComputer")}
      onBack={back}
      right={
        <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <View style={[styles.dot, { backgroundColor: online ? palette.success : palette.danger }]} />
          <Text style={[styles.pillText, { color: palette.textMuted }]}>{link}</Text>
        </View>
      }
    >
      {surfaces === null ? (
        <EmptyState message={online ? t("pcLoading") : t("pairedOfflineBody")} />
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={reload} tintColor={palette.textMuted} />}>
          {!online ? <Text style={[styles.banner, { backgroundColor: palette.surface, borderColor: palette.border, color: palette.textMuted }]}>{t("pcOfflineBanner")}</Text> : null}
          {old ? <Text style={[styles.banner, { backgroundColor: palette.surface, borderColor: palette.border, color: palette.textMuted }]}>{t("pcOldBridge")}</Text> : null}
          <View style={[styles.grid, !online && styles.faded]} pointerEvents={online ? "auto" : "none"}>
            {clip ? <ClipTile info={clip} palette={palette} /> : null}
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
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("pcPlugins")}</Text>
              <View style={[styles.grid, !online && styles.faded]} pointerEvents={online ? "auto" : "none"}>
                {plugins.map((info) => (
                  <PluginCard key={`${info.plugin}/${info.surface}`} info={info} palette={palette} />
                ))}
              </View>
            </>
          ) : null}
          <View style={styles.rows}>
            <LinkRow icon="shield" label={t("pcManage")} onPress={() => router.push("/grants")} />
            <LinkRow icon="list" label={t("auditTitle")} onPress={() => router.push("/audit")} />
          </View>
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, paddingBottom: 32, gap: 12 },
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: 10 },
  faded: { opacity: 0.5 },
  label: { fontSize: 13, fontWeight: "700", marginTop: 6, marginLeft: 4 },
  banner: { fontSize: 14, lineHeight: 20, padding: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  rows: { gap: 8, marginTop: 6 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, height: 52, paddingHorizontal: 16, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  rowText: { flex: 1, fontSize: 15, fontWeight: "600" },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, height: 28, paddingHorizontal: 10, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  dot: { width: 6, height: 6, borderRadius: 3 },
  pillText: { fontSize: 12, fontWeight: "700" },
  tileText: { fontSize: 14 },
});
