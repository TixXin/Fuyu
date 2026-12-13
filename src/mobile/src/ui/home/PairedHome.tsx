import { router } from "expo-router";
import { StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { connection, type ConnectionSnapshot } from "../../core/connection.ts";
import { errorKey, linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { StateNotice, useLoadingTimeout } from "../StateNotice.tsx";
import { ClipboardTile } from "./ClipboardTile.tsx";
import { onlineSummary } from "./computerGroups.ts";
import { HomeTopbar, StatusRow } from "./HomeTopbar.tsx";
import { SessionList } from "./SessionList.tsx";

type Props = { snap: ConnectionSnapshot; onScan: () => void; onSettings: () => void };

export function PairedHome({ snap, onScan, onSettings }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const multi = snap.computers.length > 1;
  const summary = onlineSummary(snap.computers);
  const online = snap.state === "online";
  const connecting = snap.state === "connecting";
  const connectingSlow = useLoadingTimeout(connecting && !multi, snap.focusId ?? "");
  const single = online ? t("homeLinkedVia", { link: t(linkKey(snap.link)) }) : connecting ? t("homeConnecting") : t("pairedOffline");
  const label = multi ? t("computersOnline", summary) : single;
  const tone = multi ? (summary.online > 0 ? "ok" : snap.computers.some((item) => item.state === "connecting") ? "muted" : "warn") : online ? "ok" : connecting ? "muted" : "warn";
  const meta = !multi && online && snap.latencyMs != null ? `${snap.latencyMs} ms` : t("homeEncrypted");
  const problem = errorKey(snap.error);

  const header = (
    <View style={styles.header}>
      <Text numberOfLines={2} maxFontSizeMultiplier={1.4} accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
        {multi ? t("tabSessions") : snap.paired?.desktop.name || t("settingsComputer")}
      </Text>
      {!online && !multi ? (
        <View style={styles.noticeWrap}>
          {connecting ? (
            <StateNotice
              compact
              kind={connectingSlow ? "error" : "loading"}
              title={t("homeConnectingTitle")}
              body={connectingSlow ? t("homeConnectingSlowBody") : t("homeConnectingBody")}
              action={connectingSlow ? { label: t("stateRetry"), onPress: () => void connection.reconnect() } : undefined}
            />
          ) : (
            <StateNotice
              compact
              kind="offline"
              title={t("homeOfflineTitle")}
              body={problem && snap.error !== "NO_LINK" ? t(problem) : t("pairedOfflineBody")}
              action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect() }}
            />
          )}
        </View>
      ) : null}
      {online && !multi ? <ClipboardTile palette={palette} /> : null}
    </View>
  );

  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <HomeTopbar palette={palette} onScan={onScan} onSettings={onSettings} />
      <StatusRow palette={palette} label={label} tone={tone} meta={meta} hint={t("pcOpenHint")} onPress={() => router.push(multi ? "/computers" : "/computer")} />
      <SessionList palette={palette} header={header} />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  header: { paddingTop: 10 },
  title: { paddingHorizontal: 8, fontSize: 32, lineHeight: 38, fontWeight: "800", letterSpacing: -0.8 },
  noticeWrap: { marginTop: 12 },
});
