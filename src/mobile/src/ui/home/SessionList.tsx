import { router } from "expo-router";
import { useEffect, useMemo, useState } from "react";
import { ActivityIndicator, Pressable, RefreshControl, SectionList, StyleSheet, Text, View } from "react-native";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useRpc } from "../../core/useRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { folderName, lightKey, lightMood, providerName } from "../agents.ts";
import { useApprovals } from "../approvals/useApprovals.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { useAgo } from "../useAgo.ts";
import { RowApproval } from "./RowApproval.tsx";
import { groupSessions, inlineApprovals, pendingBySession } from "./sessionGroups.ts";
import { pendingFromSessions, replyLine, runningMinutes } from "./sessionMeta.ts";

export type SessionEntry = { key: string; provider: string; sessionId: string; title: string | null; cwd: string | null; light: string; updatedAt: number; remoteHost: string | null; lastReply?: string; turnStartedAt?: number; pendingApprovals?: number };

const CLOCK_MS = 30_000;

function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_MS);
    return () => clearInterval(timer);
  }, []);
  return now;
}

function stateColor(light: string, palette: Palette): string {
  if (light === "needs" || light === "yourTurn") return palette.wait;
  if (light === "working") return palette.run;
  if (light === "failed") return palette.danger;
  return palette.textMuted;
}

export function SessionList({ palette, online }: { palette: Palette; online: boolean }) {
  const t = useText();
  const ago = useAgo();
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"]);
  const { list: approvalList, approvals, deciding, decide } = useApprovals();
  const inline = useMemo(() => inlineApprovals(approvals), [approvals]);
  const now = useClock();
  useEffect(() => {
    if (list.data?.sessions) markSessionsBusy(list.data.sessions);
  }, [list.data]);
  const approvalsKnown = approvalList.data !== null;
  const pending = useMemo(() => (approvalsKnown ? pendingBySession(approvals) : pendingFromSessions(list.data?.sessions ?? [])), [approvalsKnown, approvals, list.data]);
  const sections = useMemo(() => (list.data ? groupSessions(list.data.sessions ?? [], pending) : null), [list.data, pending]);

  if (sections === null) {
    return <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : null}</View>;
  }
  return (
    <SectionList
      sections={sections}
      keyExtractor={(item) => item.key}
      contentContainerStyle={styles.list}
      stickySectionHeadersEnabled={false}
      refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={list.reload} tintColor={palette.textMuted} />}
      renderSectionHeader={({ section }) => <Text style={[styles.section, { color: palette.textMuted }]}>{t(section.title)}</Text>}
      ItemSeparatorComponent={() => <View style={styles.gap} />}
      ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{t("sessionsNone")}</Text>}
      renderItem={({ item }) => {
        const place = [providerName(item.provider), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
        const title = item.title?.trim() || t("sessionsUntitled");
        const waiting = pending.get(item.sessionId) ?? 0;
        const light = waiting > 0 ? "needs" : item.light;
        const state = lightKey(light);
        const minutes = waiting > 0 ? null : runningMinutes({ light, turnStartedAt: item.turnStartedAt }, now);
        const stateText = minutes === null ? (state ? t(state) : null) : t("sessionsRunningFor", { n: minutes });
        const reply = replyLine(item);
        const open = () => router.push({ pathname: "/session", params: { provider: item.provider, sessionId: item.sessionId, title, light } });
        const ask = inline.get(item.sessionId);
        return (
          <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border, opacity: online ? 1 : 0.55 }]}>
            <Pressable accessibilityRole="button" onPress={open} style={({ pressed }) => [styles.row, { opacity: pressed ? 0.7 : 1 }]}>
              <Jellyfish mood={lightMood(light)} height={26} light={palette.scheme === "light"} still />
              <View style={styles.main}>
                <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
                  {title}
                </Text>
                <Text numberOfLines={1} style={[styles.meta, { color: palette.textMuted }]}>
                  {stateText ? <Text style={[styles.state, { color: stateColor(light, palette) }]}>{stateText} · </Text> : null}
                  {place}
                </Text>
                {reply ? (
                  <Text numberOfLines={1} style={[styles.reply, { color: palette.textMuted }]}>
                    {reply}
                  </Text>
                ) : null}
              </View>
              {waiting > 0 ? (
                <View style={[styles.badge, { backgroundColor: palette.wait }]}>
                  <Text style={styles.badgeText}>{t("sessionsPending", { count: waiting })}</Text>
                </View>
              ) : (
                <Text style={[styles.time, { color: palette.subtle }]}>{ago(item.updatedAt)}</Text>
              )}
              <Icon name="right" size={16} color={palette.subtle} />
            </Pressable>
            {ask ? <RowApproval item={ask.item} more={ask.more} busy={deciding.has(ask.item.id)} disabled={!online} onDecide={(decision) => void decide(ask.item, decision)} /> : null}
          </View>
        );
      }}
    />
  );
}

const styles = StyleSheet.create({
  center: { flex: 1, alignItems: "center", justifyContent: "center" },
  list: { paddingHorizontal: 16, paddingBottom: 32 },
  section: { fontSize: 12, fontWeight: "700", letterSpacing: 0.4, marginTop: 14, marginBottom: 8, marginHorizontal: 6 },
  gap: { height: 8 },
  empty: { fontSize: 14, textAlign: "center", marginTop: 40 },
  card: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingLeft: 14, paddingRight: 10, paddingVertical: 12 },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, fontWeight: "600" },
  meta: { fontSize: 12.5, marginTop: 2 },
  state: { fontWeight: "700" },
  reply: { fontSize: 13, marginTop: 3 },
  time: { fontSize: 12 },
  badge: { borderRadius: 10, paddingHorizontal: 8, paddingVertical: 3, maxWidth: 110 },
  badgeText: { fontSize: 11.5, fontWeight: "700", color: "#ffffff" },
});
