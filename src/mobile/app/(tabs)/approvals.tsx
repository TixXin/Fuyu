import { FlatList, RefreshControl, StyleSheet, View } from "react-native";
import { computerOf } from "../../src/core/connection.ts";
import { useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ApprovalCard } from "../../src/ui/approvals/ApprovalCard.tsx";
import { useApprovals } from "../../src/ui/approvals/useApprovals.ts";
import { EmptyState } from "../../src/ui/EmptyState.tsx";
import { Screen } from "../../src/ui/Screen.tsx";

export default function ApprovalsScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const online = snap.computers.some((item) => item.state === "online");
  const { list, approvals, deciding, decide } = useApprovals();
  const computerName = (id: string) => (snap.computers.length > 1 ? computerOf(snap, id)?.paired.desktop.name || t("settingsComputer") : undefined);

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
            <ApprovalCard item={item} computer={computerName(item.desktopId)} busy={deciding.has(item.key)} disabled={computerOf(snap, item.desktopId)?.state !== "online"} onDecide={(decision, message) => void decide(item, decision, message)} />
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
