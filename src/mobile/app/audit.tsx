import { router } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { FlatList, RefreshControl, StyleSheet, Text, View } from "react-native";
import { errorCode } from "../src/core/connection.ts";
import { readAudit, readSurfaces, surfaceErrorKey, titleText, type AuditEntry } from "../src/core/surfaces.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import type { TextKey } from "../src/i18n/zh.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { auditName } from "../src/ui/computer/auditName.ts";
import { gatewayCall } from "../src/ui/computer/useSurfaces.ts";
import { EmptyState } from "../src/ui/EmptyState.tsx";
import { Screen } from "../src/ui/Screen.tsx";

const OUTCOMES: Record<string, TextKey> = { succeeded: "auditDone", denied: "auditDenied", rateLimited: "auditLimited", failed: "auditFailed" };

const clock = (at: number) => {
  const date = new Date(at);
  return `${date.getMonth() + 1}/${date.getDate()} ${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
};

export default function AuditScreen() {
  const t = useText();
  const palette = useTheme();
  const online = useConnection().state === "online";
  const lang = useLang();
  const [entries, setEntries] = useState<AuditEntry[] | null>(null);
  const [names, setNames] = useState<ReadonlyMap<string, string>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));

  const load = useCallback(async () => {
    try {
      const [audit, listed] = await Promise.all([gatewayCall("surfaces.audit"), gatewayCall("surfaces.list").catch(() => null)]);
      setEntries(readAudit(audit));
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
    await load();
    setRefreshing(false);
  };

  return (
    <Screen title={t("auditTitle")} onBack={back}>
      <FlatList
        data={entries ?? []}
        keyExtractor={(item, index) => `${item.at}-${index}`}
        contentContainerStyle={styles.list}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={palette.textMuted} />}
        renderItem={({ item }) => {
          const bad = item.outcome !== "succeeded";
          return (
            <View style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <View style={styles.main}>
                <Text numberOfLines={1} style={[styles.what, { color: bad ? palette.danger : palette.text }]}>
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
        ListEmptyComponent={entries ? <EmptyState message={t("auditEmpty")} /> : error ? <EmptyState message={t(surfaceErrorKey(error))} /> : undefined}
        ListFooterComponent={<Text style={[styles.foot, { color: palette.subtle }]}>{t("auditFoot")}</Text>}
      />
    </Screen>
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingBottom: 32, gap: 8 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, padding: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0, gap: 2 },
  what: { fontSize: 15, fontWeight: "600" },
  who: { fontSize: 13 },
  time: { fontSize: 12, fontVariant: ["tabular-nums"] },
  foot: { fontSize: 13, lineHeight: 19, marginTop: 8, marginHorizontal: 6 },
});
