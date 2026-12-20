import { router } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { FlatList, RefreshControl, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { errorCode } from "../src/core/connection.ts";
import { readAudit, readSurfaces, surfaceErrorKey, titleText, type AuditEntry } from "../src/core/surfaces.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import type { TextKey } from "../src/i18n/zh.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { providerName } from "../src/ui/agents.ts";
import { auditName } from "../src/ui/computer/auditName.ts";
import { gatewayCall } from "../src/ui/computer/useSurfaces.ts";
import { isLargeFontScale } from "../src/ui/fontScale.ts";
import { parseNewSessionLog, type NewSessionLogItem } from "../src/ui/newSession/newSessionState.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";

const OUTCOMES: Record<string, TextKey> = { succeeded: "auditDone", denied: "auditDenied", rateLimited: "auditLimited", failed: "auditFailed" };

type CombinedRow =
  | { kind: "surface"; at: number; item: AuditEntry }
  | { kind: "newSession"; at: number; item: NewSessionLogItem };

const clock = (at: number) => {
  const date = new Date(at);
  return `${date.getMonth() + 1}/${date.getDate()} ${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
};

export default function AuditScreen() {
  const t = useText();
  const palette = useTheme();
  const online = useConnection().state === "online";
  const aboutMethods = useAboutMethods(online);
  const lang = useLang();
  const large = isLargeFontScale(useWindowDimensions().fontScale);
  const [rows, setRows] = useState<CombinedRow[] | null>(null);
  const [names, setNames] = useState<ReadonlyMap<string, string>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [retryTick, setRetryTick] = useState(0);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));

  const load = useCallback(async () => {
    try {
      const [audit, listed, newSessionRaw] = await Promise.all([
        gatewayCall("surfaces.audit"),
        gatewayCall("surfaces.list").catch(() => null),
        gatewayCall("agents.newSessionLog", { limit: 20 }).catch(() => null),
      ]);
      const surfaceRows: CombinedRow[] = readAudit(audit).map((item) => ({ kind: "surface", at: item.at, item }));
      const launchRows: CombinedRow[] = parseNewSessionLog(newSessionRaw).map((item) => ({ kind: "newSession", at: item.at, item }));
      setRows([...surfaceRows, ...launchRows].sort((a, b) => b.at - a.at));
      setNames(new Map(readSurfaces(listed).map((item) => [item.plugin, titleText(item.title, lang, item.plugin)])));
      setError(null);
    } catch (failure) {
      setError(errorCode(failure));
    }
  }, [lang]);

  useEffect(() => {
    if (online) void load();
  }, [online, load]);

  const refresh = async () => {
    setRefreshing(true);
    setRetryTick((n) => n + 1);
    await load();
    setRefreshing(false);
  };

  const timedOut = useLoadTimeout(online && rows === null && !error, retryTick);
  const state = resolveScreenState({
    online,
    hasData: rows !== null,
    isEmpty: rows !== null && rows.length === 0,
    error,
    timedOut,
    requiredMethod: "surfaces.audit",
    aboutMethods,
  });

  return (
    <Screen title={t("auditTitle")} onBack={back}>
      {state === "oldDesktop" ? (
        <ScreenState kind="oldDesktop" message={t("auditOldBridge")} />
      ) : state === "offline" ? (
        <ScreenState kind="offline" message={t("pairedOfflineBody")} />
      ) : state === "error" ? (
        <ScreenState kind="error" message={timedOut ? t("stateTimeout") : error ? t(surfaceErrorKey(error)) : t("stateLoadFailed")} onAction={() => void refresh()} />
      ) : state === "loading" ? (
        <ScreenState kind="loading" message={t("auditLoading")} />
      ) : (
        <FlatList
          data={rows ?? []}
          keyExtractor={(row, index) => `${row.kind}-${row.at}-${index}`}
          contentContainerStyle={rows && rows.length ? styles.list : styles.grow}
          refreshControl={<RefreshControl refreshing={refreshing} onRefresh={() => void refresh()} tintColor={palette.textMuted} />}
          renderItem={({ item: row }) => {
            if (row.kind === "newSession") {
              const entry = row.item;
              const bad = !entry.accepted;
              const statusText = entry.accepted
                ? entry.pending
                  ? t("newSessionAuditPending")
                  : t("newSessionAuditStarted")
                : t("newSessionAuditDenied");
              const title = t("newSessionAuditTitle", { agent: providerName(entry.provider), dir: entry.dirLabel });
              return (
                <View style={[styles.row, large && styles.stacked, { backgroundColor: palette.surface, borderColor: palette.border }]}>
                  <View style={large ? styles.wide : styles.main}>
                    <Text numberOfLines={large ? 6 : 3} style={[styles.what, { color: bad ? palette.danger : palette.text }]}>
                      {title} · {statusText}
                    </Text>
                    <Text numberOfLines={1} style={[styles.who, { color: palette.textMuted }]}>
                      {entry.permissionMode}
                    </Text>
                  </View>
                  <Text style={[styles.time, { color: palette.subtle }]}>{clock(entry.at)}</Text>
                </View>
              );
            }
            const item = row.item;
            const bad = item.outcome !== "succeeded";
            return (
              <View style={[styles.row, large && styles.stacked, { backgroundColor: palette.surface, borderColor: palette.border }]}>
                <View style={large ? styles.wide : styles.main}>
                  <Text numberOfLines={large ? 6 : 3} style={[styles.what, { color: bad ? palette.danger : palette.text }]}>
                    {auditName(item, t, names)} · {t(OUTCOMES[item.outcome] ?? "auditFailed")}
                  </Text>
                  <Text numberOfLines={1} style={[styles.who, { color: palette.textMuted }]}>
                    {item.device}
                  </Text>
                </View>
                <Text style={[styles.time, { color: palette.subtle }]}>{clock(item.at)}</Text>
              </View>
            );
          }}
          ListEmptyComponent={<ScreenState kind="empty" message={t("auditEmpty")} />}
          ListFooterComponent={<Text style={[styles.foot, { color: palette.subtle }]}>{t("auditFoot")}</Text>}
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingBottom: 32, gap: 8 },
  grow: { flexGrow: 1, paddingHorizontal: 16, paddingBottom: 32 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, padding: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  stacked: { flexDirection: "column", alignItems: "flex-start" },
  main: { flex: 1, minWidth: 0, gap: 2 },
  wide: { alignSelf: "stretch", gap: 2 },
  what: { fontSize: 15, fontWeight: "600" },
  who: { fontSize: 13 },
  time: { fontSize: 12, fontVariant: ["tabular-nums"] },
  foot: { fontSize: 13, lineHeight: 19, marginTop: 8, marginHorizontal: 6 },
});
