import { useCallback, useEffect, useState } from "react";
import { ActivityIndicator, FlatList, RefreshControl, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import type { JellyMood } from "../jelly/jellyShape.ts";

export type SessionEntry = { key: string; provider: string; sessionId: string; title: string | null; cwd: string | null; light: string; updatedAt: number; remoteHost: string | null };

const MOOD: Record<string, JellyMood> = { needs: "waiting", yourTurn: "waiting", working: "running", failed: "failed", stale: "stale", done: "done" };
const PROVIDER: Record<string, string> = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", gemini: "Gemini CLI", grok: "Grok", opencode: "OpenCode", qwen: "Qwen Code", kimi: "Kimi" };

function folder(cwd: string | null): string | null {
  if (!cwd) return null;
  const parts = cwd.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? null;
}

function useAgo() {
  const t = useText();
  return (at: number) => {
    const ms = at > 1e12 ? at : at * 1000;
    const minutes = Math.floor((Date.now() - ms) / 60000);
    if (minutes < 1) return t("timeJustNow");
    if (minutes < 60) return t("timeMinutes", { n: minutes });
    if (minutes < 60 * 24) return t("timeHours", { n: Math.floor(minutes / 60) });
    return t("timeDays", { n: Math.floor(minutes / 1440) });
  };
}

export function SessionList({ palette, online }: { palette: Palette; online: boolean }) {
  const t = useText();
  const ago = useAgo();
  const [sessions, setSessions] = useState<SessionEntry[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const load = useCallback(async () => {
    const client = connection.rpc;
    if (!client) return;
    try {
      const result = await client.request<{ sessions?: SessionEntry[] }>("agents.sessions");
      const list = Array.isArray(result?.sessions) ? result.sessions : [];
      setSessions([...list].sort((a, b) => b.updatedAt - a.updatedAt));
    } catch {
      setSessions((current) => current ?? []);
    }
  }, []);

  useEffect(() => {
    if (!online) return undefined;
    void load();
    const off = connection.rpc?.on("agents.changed", () => void load());
    return () => off?.();
  }, [online, load]);

  const refresh = async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  };

  if (sessions === null) {
    return <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : null}</View>;
  }
  return (
    <FlatList
      data={sessions}
      keyExtractor={(item) => item.key}
      contentContainerStyle={styles.list}
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={palette.textMuted} />}
      ListHeaderComponent={<Text style={[styles.section, { color: palette.textMuted }]}>{t("sessionsTitle")}</Text>}
      ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{t("sessionsNone")}</Text>}
      renderItem={({ item }) => {
        const place = [PROVIDER[item.provider] ?? item.provider, folder(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
        return (
          <View style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Jellyfish mood={MOOD[item.light] ?? "idle"} height={26} light={palette.scheme === "light"} still />
            <View style={styles.main}>
              <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
                {item.title?.trim() || t("sessionsUntitled")}
              </Text>
              <Text numberOfLines={1} style={[styles.meta, { color: palette.textMuted }]}>
                {place}
              </Text>
            </View>
            <Text style={[styles.time, { color: palette.subtle }]}>{ago(item.updatedAt)}</Text>
          </View>
        );
      }}
    />
  );
}

const styles = StyleSheet.create({
  center: { flex: 1, alignItems: "center", justifyContent: "center" },
  list: { paddingHorizontal: 16, paddingBottom: 32, gap: 8 },
  section: { fontSize: 12, fontWeight: "700", letterSpacing: 0.4, marginTop: 14, marginBottom: 4, marginHorizontal: 6 },
  empty: { fontSize: 14, textAlign: "center", marginTop: 40 },
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 12, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, fontWeight: "600" },
  meta: { fontSize: 12.5, marginTop: 2 },
  time: { fontSize: 12 },
});
