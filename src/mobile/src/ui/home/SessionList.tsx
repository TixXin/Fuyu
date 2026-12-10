import { router } from "expo-router";
import { ActivityIndicator, FlatList, Pressable, RefreshControl, StyleSheet, Text, View } from "react-native";
import { useRpc } from "../../core/useRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { folderName, lightMood, providerName } from "../agents.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useAgo } from "../useAgo.ts";

export type SessionEntry = { key: string; provider: string; sessionId: string; title: string | null; cwd: string | null; light: string; updatedAt: number; remoteHost: string | null };

export function SessionList({ palette, online }: { palette: Palette; online: boolean }) {
  const t = useText();
  const ago = useAgo();
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"]);
  const sessions = list.data ? [...(list.data.sessions ?? [])].sort((a, b) => b.updatedAt - a.updatedAt) : null;

  if (sessions === null) {
    return <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : null}</View>;
  }
  return (
    <FlatList
      data={sessions}
      keyExtractor={(item) => item.key}
      contentContainerStyle={styles.list}
      refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={list.reload} tintColor={palette.textMuted} />}
      ListHeaderComponent={<Text style={[styles.section, { color: palette.textMuted }]}>{t("sessionsTitle")}</Text>}
      ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{t("sessionsNone")}</Text>}
      renderItem={({ item }) => {
        const place = [providerName(item.provider), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
        const title = item.title?.trim() || t("sessionsUntitled");
        const open = () => router.push({ pathname: "/session", params: { provider: item.provider, sessionId: item.sessionId, title, light: item.light } });
        return (
          <Pressable accessibilityRole="button" onPress={open} style={({ pressed }) => [styles.row, { backgroundColor: palette.surface, borderColor: palette.border, opacity: pressed ? 0.7 : 1 }]}>
            <Jellyfish mood={lightMood(item.light)} height={26} light={palette.scheme === "light"} still />
            <View style={styles.main}>
              <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
                {title}
              </Text>
              <Text numberOfLines={1} style={[styles.meta, { color: palette.textMuted }]}>
                {place}
              </Text>
            </View>
            <Text style={[styles.time, { color: palette.subtle }]}>{ago(item.updatedAt)}</Text>
            <Icon name="right" size={16} color={palette.subtle} />
          </Pressable>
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
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingLeft: 14, paddingRight: 10, paddingVertical: 12, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, fontWeight: "600" },
  meta: { fontSize: 12.5, marginTop: 2 },
  time: { fontSize: 12 },
});
