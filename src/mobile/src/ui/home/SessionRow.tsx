import { router } from "expo-router";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useAgo } from "../useAgo.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { folderName, lightKey, lightMood, providerName } from "../agents.ts";
import type { TaggedApproval } from "../approvals/taggedApprovals.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { RowApproval } from "./RowApproval.tsx";
import { replyLine, runningMinutes } from "./sessionMeta.ts";
import { wasBusyBeforeOffline } from "./computerGroups.ts";

export type SessionEntry = { key: string; provider: string; sessionId: string; title: string | null; cwd: string | null; light: string; updatedAt: number; remoteHost: string | null; lastReply?: string; turnStartedAt?: number; pendingApprovals?: number };

export type RowApprovalProps = { ask: { item: TaggedApproval; more: number } | undefined; deciding: Set<string>; onDecide: (item: TaggedApproval, decision: "allow" | "deny") => void };

type Props = {
  palette: Palette;
  desktopId: string;
  item: SessionEntry;
  online: boolean;
  waiting: number;
  now: number;
  beforeOffline?: boolean;
  approval: RowApprovalProps;
};

function stateColor(light: string, palette: Palette): string {
  if (light === "needs" || light === "yourTurn") return palette.wait;
  if (light === "working") return palette.run;
  if (light === "failed") return palette.danger;
  return palette.textMuted;
}

export function SessionRow({ palette, desktopId, item, online, waiting, now, beforeOffline, approval }: Props) {
  const t = useText();
  const ago = useAgo();
  const place = [providerName(item.provider), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
  const title = item.title?.trim() || t("sessionsUntitled");
  const light = waiting > 0 ? "needs" : item.light;
  const state = lightKey(light);
  const minutes = waiting > 0 || (!online && beforeOffline) ? null : runningMinutes({ light, turnStartedAt: item.turnStartedAt }, now);
  const earlier = !online && beforeOffline && state && wasBusyBeforeOffline(light) ? t("sessionsBeforeOffline", { state: t(state) }) : null;
  const stateText = earlier ?? (minutes === null ? (state ? t(state) : null) : t("sessionsRunningFor", { n: minutes }));
  const reply = replyLine(item);
  const open = () => router.push({ pathname: "/session", params: { desktopId, provider: item.provider, sessionId: item.sessionId, title, light } });
  const ask = approval.ask;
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
      {ask ? <RowApproval item={ask.item} more={ask.more} busy={approval.deciding.has(ask.item.key)} disabled={!online} onDecide={(decision) => approval.onDecide(ask.item, decision)} onOpen={open} /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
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
