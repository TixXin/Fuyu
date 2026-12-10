import { useState } from "react";
import { Alert, FlatList, RefreshControl, StyleSheet, Text, View } from "react-native";
import { connection, errorCode } from "../../src/core/connection.ts";
import { errorKey, useConnection } from "../../src/core/useConnection.ts";
import { useRpc } from "../../src/core/useRpc.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ApprovalCard, type Approval } from "../../src/ui/approvals/ApprovalCard.tsx";
import { EmptyState } from "../../src/ui/EmptyState.tsx";
import { Screen } from "../../src/ui/Screen.tsx";

export default function ApprovalsScreen() {
  const t = useText();
  const palette = useTheme();
  const online = useConnection().state === "online";
  const list = useRpc<{ approvals?: Approval[] }>("approvals.list", undefined, ["approvals.arrived", "approvals.closed"]);
  const [deciding, setDeciding] = useState<Set<number>>(new Set());
  const approvals = list.data?.approvals ?? [];

  const decide = async (item: Approval, decision: "allow" | "deny", message?: string) => {
    const client = connection.rpc;
    if (!client) return;
    setDeciding((current) => new Set(current).add(item.id));
    try {
      await client.request("approvals.decide", message ? { id: item.id, decision, message } : { id: item.id, decision });
      await list.reload();
    } catch (failure) {
      const key = errorKey(errorCode(failure));
      Alert.alert(t("approvalFailed"), key ? t(key) : undefined);
    } finally {
      setDeciding((current) => {
        const next = new Set(current);
        next.delete(item.id);
        return next;
      });
    }
  };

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
