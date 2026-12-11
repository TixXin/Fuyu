import { router } from "expo-router";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { connection, type ConnectionSnapshot } from "../../core/connection.ts";
import { errorKey, linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { ClipboardTile } from "./ClipboardTile.tsx";
import { HomeTopbar, StatusRow } from "./HomeTopbar.tsx";
import { SessionList } from "./SessionList.tsx";

type Props = { snap: ConnectionSnapshot; onScan: () => void; onSettings: () => void };

export function PairedHome({ snap, onScan, onSettings }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const online = snap.state === "online";
  const connecting = snap.state === "connecting";
  const label = online ? t("homeLinkedVia", { link: t(linkKey(snap.link)) }) : connecting ? t("homeConnecting") : t("pairedOffline");
  const meta = online && snap.latencyMs != null ? `${snap.latencyMs} ms` : "E2EE";
  const problem = errorKey(snap.error);
  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <HomeTopbar palette={palette} onScan={onScan} onSettings={onSettings} />
      <StatusRow palette={palette} label={label} tone={online ? "ok" : connecting ? "muted" : "warn"} meta={meta} hint={t("pcOpenHint")} onPress={() => router.push("/computer")} />
      <View style={styles.hero}>
        <Text numberOfLines={1} accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
          {snap.paired?.desktop.name || t("settingsComputer")}
        </Text>
      </View>
      {online ? null : (
        <View style={[styles.offline, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <Text style={[styles.offlineText, { color: palette.textMuted }]}>{problem && snap.error !== "NO_LINK" ? t(problem) : t("pairedOfflineBody")}</Text>
          {connecting ? null : (
            <Pressable accessibilityRole="button" onPress={() => void connection.reconnect()} style={[styles.retry, { backgroundColor: palette.ink }]}>
              <Text style={[styles.retryText, { color: palette.onInk }]}>{t("pairedRetry")}</Text>
            </Pressable>
          )}
        </View>
      )}
      {online ? <ClipboardTile palette={palette} /> : null}
      <SessionList palette={palette} online={online} />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  hero: { paddingHorizontal: 24, paddingTop: 14 },
  title: { fontSize: 32, lineHeight: 38, fontWeight: "800", letterSpacing: -0.8 },
  offline: { marginHorizontal: 16, marginTop: 14, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, padding: 16, gap: 12 },
  offlineText: { fontSize: 14, lineHeight: 20 },
  retry: { alignSelf: "flex-start", height: 38, paddingHorizontal: 16, borderRadius: 19, alignItems: "center", justifyContent: "center" },
  retryText: { fontSize: 14, fontWeight: "600" },
});
