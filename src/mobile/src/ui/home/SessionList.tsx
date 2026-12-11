import { useEffect, useMemo, useState } from "react";
import { ActivityIndicator, RefreshControl, SectionList, StyleSheet, Text, View } from "react-native";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useFleetRpc } from "../../core/useFleetRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useApprovals } from "../approvals/useApprovals.ts";
import { buildComputerGroups } from "./computerGroups.ts";
import { ComputerSections } from "./ComputerSections.tsx";
import { groupSessions, inlineApprovals, pendingBySession } from "./sessionGroups.ts";
import { pendingFromSessions } from "./sessionMeta.ts";
import { SessionRow, type RowApprovalProps, type SessionEntry } from "./SessionRow.tsx";

const CLOCK_MS = 30_000;

function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_MS);
    return () => clearInterval(timer);
  }, []);
  return now;
}

export function SessionList({ palette }: { palette: Palette }) {
  const t = useText();
  const { computers } = useConnection();
  const fleet = useFleetRpc<{ sessions?: SessionEntry[] }>("agents.sessions", ["agents.changed"]);
  const { list: approvalList, approvals, deciding, decide } = useApprovals();
  const now = useClock();
  useEffect(() => {
    for (const [id, answer] of Object.entries(fleet.byDesktop)) if (answer?.sessions) markSessionsBusy(id, answer.sessions);
  }, [fleet.byDesktop]);

  const approvalsOf = useMemo(() => {
    const byDesktop = new Map<string, typeof approvals>();
    for (const item of approvals) byDesktop.set(item.desktopId, [...(byDesktop.get(item.desktopId) ?? []), item]);
    return (id: string) => byDesktop.get(id) ?? [];
  }, [approvals]);
  const approvalsKnown = approvalList.data !== null;
  const pendingOf = (id: string, sessions: SessionEntry[] | undefined) => (approvalsKnown ? pendingBySession(approvalsOf(id)) : pendingFromSessions(sessions ?? []));
  const rowApproval = (id: string, sessionId: string): RowApprovalProps => ({
    ask: inlineApprovals(approvalsOf(id)).get(sessionId),
    deciding,
    onDecide: (item, decision) => void decide(item, decision),
  });
  const renderRow = (id: string, online: boolean, beforeOffline: boolean, pending: Map<string, number>, item: SessionEntry) => (
    <SessionRow palette={palette} desktopId={id} item={item} online={online} waiting={pending.get(item.sessionId) ?? 0} now={now} beforeOffline={beforeOffline} approval={rowApproval(id, item.sessionId)} />
  );

  if (computers.length > 1) {
    const groups = buildComputerGroups(computers, (id) => fleet.byDesktop[id]?.sessions ?? (fleet.byDesktop[id] ? [] : undefined), (id) => pendingOf(id, fleet.byDesktop[id]?.sessions));
    return (
      <ComputerSections
        palette={palette}
        groups={groups}
        refreshing={fleet.refreshing}
        onRefresh={() => void fleet.reload()}
        renderRow={(item, group) => renderRow(group.computer.id, group.live, true, pendingOf(group.computer.id, fleet.byDesktop[group.computer.id]?.sessions), item)}
      />
    );
  }

  const only = computers[0];
  const answer = only ? fleet.byDesktop[only.id] : undefined;
  const online = only?.state === "online";
  const pending = only ? pendingOf(only.id, answer?.sessions) : new Map<string, number>();
  const sections = answer && only ? groupSessions(answer.sessions ?? [], pending) : null;
  if (sections === null || !only) {
    return <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : null}</View>;
  }
  return (
    <SectionList
      sections={sections}
      keyExtractor={(item) => item.key}
      contentContainerStyle={styles.list}
      stickySectionHeadersEnabled={false}
      refreshControl={<RefreshControl refreshing={fleet.refreshing} onRefresh={() => void fleet.reload()} tintColor={palette.textMuted} />}
      renderSectionHeader={({ section }) => <Text style={[styles.section, { color: palette.textMuted }]}>{t(section.title)}</Text>}
      ItemSeparatorComponent={() => <View style={styles.gap} />}
      ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{t("sessionsNone")}</Text>}
      renderItem={({ item }) => renderRow(only.id, online, false, pending, item)}
    />
  );
}

const styles = StyleSheet.create({
  center: { flex: 1, alignItems: "center", justifyContent: "center" },
  list: { paddingHorizontal: 16, paddingBottom: 32 },
  section: { fontSize: 12, fontWeight: "700", letterSpacing: 0.4, marginTop: 14, marginBottom: 8, marginHorizontal: 6 },
  gap: { height: 8 },
  empty: { fontSize: 14, textAlign: "center", marginTop: 40 },
});
