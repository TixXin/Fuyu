import { router } from "expo-router";
import { StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { computerOf, connection, type ConnectionSnapshot } from "../../core/connection.ts";
import { offlineNotice } from "../../core/offlineNotice.ts";
import { errorKey, linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_TITLE } from "../fontScale.ts";
import { CONTENT_MAX_WIDTH } from "../layout.ts";
import { StateNotice, useLoadingTimeout } from "../StateNotice.tsx";
import { onlineSummary } from "./computerGroups.ts";
import { isRevokedError, resolveSingleOfflineNotice } from "./homeState.ts";
import { HomeTopbar, StatusRow } from "./HomeTopbar.tsx";
import { SessionList } from "./SessionList.tsx";
import { NEW_SESSION_ROUTE } from "../newSession/newSessionState.ts";
import { useNewSessionOptions } from "../newSession/useNewSessionEntry.ts";

type Props = { snap: ConnectionSnapshot; onScan: () => void };

export function PairedHome({ snap, onScan }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const multi = snap.computers.length > 1;
  const summary = onlineSummary(snap.computers);
  const online = snap.state === "online";
  const connecting = snap.state === "connecting";
  const revoked = !online && !connecting && isRevokedError(snap.error);
  const connectingSlow = useLoadingTimeout(connecting && !multi, snap.focusId ?? "");
  const singleNotice = resolveSingleOfflineNotice({ state: snap.state, error: snap.error, connectingSlow });
  const single = online ? t("homeLinkedVia", { link: t(linkKey(snap.link)) }) : connecting ? t("homeConnecting") : revoked ? t("homeRevokedTitle") : t("pairedOffline");
  const label = multi ? t("computersOnline", summary) : single;
  const tone = multi ? (summary.online > 0 ? "ok" : snap.computers.some((item) => item.state === "connecting") ? "muted" : "warn") : online ? "ok" : connecting ? "muted" : "warn";
  const meta = !multi && online && snap.latencyMs != null ? `${snap.latencyMs} ms` : t("homeEncrypted");
  const problem = errorKey(snap.error);
  const problemNotice = offlineNotice(snap.error);
  const focusedComputer = computerOf(snap, snap.focusId);
  const newSessionEntry = useNewSessionOptions(focusedComputer, snap.demo);
  const openNewSession = newSessionEntry.available
    ? () => router.push({ pathname: NEW_SESSION_ROUTE, params: snap.focusId ? { desktopId: snap.focusId } : {} })
    : undefined;

  const header = (
    <View style={styles.header}>
      <Text numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_TITLE} accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
        {t("tabSessions")}
      </Text>
      {singleNotice.kind !== "none" && !multi ? (
        <View style={styles.noticeWrap}>
          {singleNotice.kind === "connecting" ? (
            <StateNotice
              compact
              kind={singleNotice.slow ? "error" : "loading"}
              title={t("homeConnectingTitle")}
              body={singleNotice.slow ? t("homeConnectingSlowBody") : t("homeConnectingBody")}
              action={singleNotice.slow ? { label: t("stateRetry"), onPress: () => void connection.reconnect() } : undefined}
            />
          ) : singleNotice.kind === "revoked" ? (
            <StateNotice
              compact
              kind="no-permission"
              title={t("homeRevokedTitle")}
              body={t("errNOT_PAIRED")}
              action={{ label: t("homeRepairAction"), onPress: onScan }}
            />
          ) : (
            <StateNotice
              compact
              kind="offline"
              title={problemNotice ? t(problemNotice.titleKey) : t("homeOfflineTitle")}
              body={problemNotice ? t(problemNotice.bodyKey) : problem && snap.error !== "NO_LINK" ? t(problem) : t("pairedOfflineBody")}
              action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect() }}
            />
          )}
        </View>
      ) : null}
    </View>
  );

  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={styles.column}>
        <HomeTopbar palette={palette} onScan={onScan} onNewSession={openNewSession} />
        <StatusRow palette={palette} label={label} tone={tone} meta={meta} />
        <SessionList palette={palette} header={header} onScan={onScan} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  header: { paddingTop: 10 },
  title: { paddingHorizontal: 8, fontSize: 32, lineHeight: 38, fontWeight: "800", letterSpacing: -0.8 },
  noticeWrap: { marginTop: 12 },
});
