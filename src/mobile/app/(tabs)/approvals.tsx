import { FlatList, RefreshControl, StyleSheet, View } from "react-native";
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
  const online = useConnection().state === "online";
  const { list, approvals, deciding, decide } = useApprovals();

  return (
    <Screen title={t("tabApprovals")}>
      {!online && list.data === null ? (
        <EmptyState message={t("pairedOfflineBody")} />
      ) : (
        <FlatList
          data={approvals}
          keyExtractor={(item) => String(item.id)}
          contentContainerStyle={approvals.length ? styles.list : styles.fill}
          refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={list.reload} tintColor={palette.textMuted} />}
          ListEmptyComponent={
            <View style={styles.fill}>
              <EmptyState message={t("approvalsEmpty")} />
            </View>
          }
          renderItem={({ item }) => <ApprovalCard item={item} busy={deciding.has(item.id)} disabled={!online} onDecide={(decision, message) => void decide(item, decision, message)} />}
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingTop: 8, paddingBottom: 32, gap: 12 },
  fill: { flexGrow: 1 },
});
