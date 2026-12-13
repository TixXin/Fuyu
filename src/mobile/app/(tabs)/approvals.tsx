import { useMemo } from "react";
import { FlatList, RefreshControl, StyleSheet, View } from "react-native";
import { computerOf } from "../../src/core/connection.ts";
import { useConnection } from "../../src/core/useConnection.ts";
import { useFleetRpc } from "../../src/core/useFleetRpc.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ApprovalCard } from "../../src/ui/approvals/ApprovalCard.tsx";
import type { TaggedApproval } from "../../src/ui/approvals/taggedApprovals.ts";
import { useApprovals } from "../../src/ui/approvals/useApprovals.ts";
import { EmptyState } from "../../src/ui/EmptyState.tsx";
import { Screen } from "../../src/ui/Screen.tsx";

type SessionTitleItem = { provider: string; sessionId: string; title: string | null };

export default function ApprovalsScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const online = snap.computers.some((item) => item.state === "online");
  const { list, approvals, deciding, decide } = useApprovals();
  const sessions = useFleetRpc<{ sessions?: SessionTitleItem[] }>("agents.sessions", ["agents.changed"]);
  const computerName = (id: string) => (snap.computers.length > 1 ? computerOf(snap, id)?.paired.desktop.name || t("settingsComputer") : undefined);
  const computerLabel = (id: string) => computerOf(snap, id)?.paired.desktop.name || t("settingsComputer");

  const sessionTitles = useMemo(() => {
    const map = new Map<string, string>();
    for (const [desktopId, answer] of Object.entries(sessions.byDesktop)) {
      for (const entry of answer?.sessions ?? []) {
        const trimmed = entry.title?.trim();
        if (trimmed) map.set(`${desktopId}\u0000${entry.provider}\u0000${entry.sessionId}`, trimmed);
      }
    }
    return map;
  }, [sessions.byDesktop]);

  const sessionTitleOf = (item: TaggedApproval) =>
    sessionTitles.get(`${item.desktopId}\u0000${item.agent}\u0000${item.sessionId}`);

  return (
    <Screen title={t("tabApprovals")}>
      {!online && list.data === null ? (
        <EmptyState message={t("pairedOfflineBody")} />
      ) : (
        <FlatList
          data={approvals}
          keyExtractor={(item) => item.key}
          contentContainerStyle={approvals.length ? styles.list : styles.fill}
          refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={list.reload} tintColor={palette.textMuted} />}
          ListEmptyComponent={
            <View style={styles.fill}>
              <EmptyState message={t("approvalsEmpty")} />
            </View>
          }
          renderItem={({ item }) => (
            <ApprovalCard
              item={item}
              computer={computerName(item.desktopId)}
              computerLabel={computerLabel(item.desktopId)}
              sessionTitle={sessionTitleOf(item)}
              busy={deciding.has(item.key)}
              disabled={computerOf(snap, item.desktopId)?.state !== "online"}
              onDecide={(decision, options) => void decide(item, decision, options)}
            />
          )}
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingTop: 8, paddingBottom: 32, gap: 12 },
  fill: { flexGrow: 1 },
});
