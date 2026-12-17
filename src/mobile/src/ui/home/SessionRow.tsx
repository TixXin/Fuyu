import { router } from "expo-router";
import { Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { buildSessionRouteParams } from "../../core/routeParams.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { folderName, lightKey, lightMood, providerName } from "../agents.ts";
import type { ApprovalDecisionChoice, DecideOptions } from "../approvals/sessionAllow.ts";
import type { TaggedApproval } from "../approvals/taggedApprovals.ts";
import { FONT_SCALE_CAPSULE, isLargeFontScale } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { PulseDot } from "../PulseDot.tsx";
import { useAgo } from "../useAgo.ts";
import { wasBusyBeforeOffline } from "./computerGroups.ts";
import { RowApproval } from "./RowApproval.tsx";
import { failureReasonSummaryKey } from "../session/failureReasonText.ts";
import { replyLine, resolveSessionRowLabel, runningMinutes, type SessionAttention } from "./sessionMeta.ts";

export type SessionEntry = { key: string; provider: string; sessionId: string; title: string | null; cwd: string | null; light: string; updatedAt: number; remoteHost: string | null; lastReply?: string; turnStartedAt?: number; pendingApprovals?: number; failureReason?: string };

export type RowApprovalProps = {
  ask: { item: TaggedApproval; more: number } | undefined;
  deciding: Set<string>;
  onDecide: (item: TaggedApproval, decision: ApprovalDecisionChoice, options?: DecideOptions) => void;
};

type Props = {
  palette: Palette;
  desktopId: string;
  item: SessionEntry;
  online: boolean;
  attention: SessionAttention;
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

export function SessionRow({ palette, desktopId, item, online, attention, now, beforeOffline, approval }: Props) {
  const t = useText();
  const ago = useAgo();
  const large = isLargeFontScale(useWindowDimensions().fontScale);
  const place = [providerName(item.provider), folderName(item.cwd), item.remoteHost].filter(Boolean).join(" · ");
  const title = item.title?.trim() || t("sessionsUntitled");
  const light = online && attention.mode === "question" ? "yourTurn" : attention.total > 0 ? "needs" : item.light;
  const state = lightKey(light);
  const minutes = !online || attention.total > 0 ? null : runningMinutes({ light, turnStartedAt: item.turnStartedAt }, now);
  const resolved = resolveSessionRowLabel({
    online,
    beforeOffline: Boolean(beforeOffline),
    light,
    lightStateKey: state,
    wasBusyBeforeOffline: wasBusyBeforeOffline(light),
    attention,
    minutes,
  });
  const stateText =
    resolved.state.kind === "beforeOffline"
      ? t("sessionsBeforeOffline", { state: t(resolved.state.stateKey) })
      : resolved.state.kind === "runningFor"
        ? t("sessionsRunningFor", { n: resolved.state.minutes })
        : resolved.state.kind === "key"
          ? t(resolved.state.key)
          : null;
  const badgeText =
    resolved.badge.kind === "questions"
      ? t("sessionsQuestions", { count: resolved.badge.count })
      : resolved.badge.kind === "mixed"
        ? t("sessionsPendingMixed", { count: resolved.badge.count })
        : resolved.badge.kind === "permissions"
          ? t("sessionsPending", { count: resolved.badge.count })
          : null;
  const reasonSummary = failureReasonSummaryKey(item.failureReason);
  const reply = reasonSummary ? t(reasonSummary) : replyLine(item);
  const open = () => {
    hapticTap();
    router.push({
      pathname: "/session",
      params: buildSessionRouteParams({ desktopId, provider: item.provider, sessionId: item.sessionId, title, light, cwd: item.cwd }),
    });
  };
  const ask = approval.ask;
  const urgent = online && (light === "needs" || light === "yourTurn" || attention.total > 0);
  const running = online && light === "working" && !urgent;
  const a11yLabel = [title, stateText, badgeText, place].filter(Boolean).join("，");
  const tail = badgeText ? (
    <View style={[styles.badge, large && styles.stacked, { backgroundColor: palette.wait }]}>
      <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.badgeText, { color: palette.onInk }]}>{badgeText}</Text>
    </View>
  ) : (
    <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.time, large && styles.stacked, { color: palette.subtle }]}>{ago(item.updatedAt)}</Text>
  );
  return (
    <View
      style={[
        styles.card,
        {
          backgroundColor: palette.surface,
          borderColor: urgent ? palette.wait : palette.border,
          opacity: online ? 1 : 0.55,
        },
      ]}
    >
      {urgent ? <View style={[styles.accentStripe, { backgroundColor: palette.wait }]} /> : null}
      {running ? <View style={[styles.accentStripe, { backgroundColor: palette.run }]} /> : null}
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={a11yLabel}
        onPress={open}
        style={({ pressed }) => [styles.row, pressed ? styles.rowPressed : null]}
      >
        <View style={styles.avatar}>
          <Jellyfish mood={lightMood(light)} height={26} light={palette.scheme === "light"} still />
          <View style={[styles.brandBadge, { backgroundColor: palette.surface, borderColor: palette.surface }]}>
            <AgentLogo provider={item.provider} size={15} />
          </View>
        </View>
        <View style={styles.main}>
          <Text numberOfLines={large ? 4 : 2} style={[styles.title, { color: palette.text }]}>
            {title}
          </Text>
          <View style={styles.metaRow}>
            {running ? <PulseDot color={palette.run} size={6} active /> : null}
            <Text numberOfLines={large ? 5 : 2} style={[styles.meta, { color: palette.textMuted }]}>
              {stateText ? <Text style={[styles.state, { color: stateColor(light, palette) }]}>{stateText} · </Text> : null}
              {place}
            </Text>
          </View>
          {reply ? (
            <Text numberOfLines={large ? 2 : 1} style={[styles.reply, { color: palette.textMuted }]}>
              {reply}
            </Text>
          ) : null}
          {large ? tail : null}
        </View>
        {large ? null : tail}
        <Icon name="right" size={16} color={palette.subtle} />
      </Pressable>
      {ask ? <RowApproval item={ask.item} more={ask.more} busy={approval.deciding.has(ask.item.key)} disabled={!online} onDecide={(decision, options) => approval.onDecide(ask.item, decision, options)} onOpen={open} /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden", position: "relative" },
  accentStripe: { position: "absolute", left: 0, top: 10, bottom: 10, width: 3, borderTopRightRadius: 2, borderBottomRightRadius: 2 },
  row: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 58, paddingLeft: 14, paddingRight: 10, paddingVertical: 12 },
  rowPressed: { opacity: 0.78, transform: [{ scale: 0.988 }] },
  avatar: { position: "relative", paddingRight: 4, paddingBottom: 3 },
  brandBadge: { position: "absolute", right: 0, bottom: 0, borderRadius: 6, borderWidth: 1.5, overflow: "hidden" },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, fontWeight: "600" },
  metaRow: { flexDirection: "row", alignItems: "center", gap: 6, marginTop: 2 },
  meta: { flex: 1, fontSize: 12.5 },
  state: { fontWeight: "700" },
  reply: { fontSize: 13, marginTop: 3 },
  time: { fontSize: 12, fontVariant: ["tabular-nums"] },
  badge: { borderRadius: 10, paddingHorizontal: 8, paddingVertical: 3, maxWidth: 120 },
  badgeText: { fontSize: 11.5, fontWeight: "700" },
  stacked: { alignSelf: "flex-start", marginTop: 6 },
});
