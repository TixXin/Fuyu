import { useState } from "react";
import { Alert } from "react-native";
import { connection, errorCode } from "../../core/connection.ts";
import { errorKey } from "../../core/useConnection.ts";
import { useRpc, type RpcState } from "../../core/useRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Approval } from "./ApprovalCard.tsx";

export type Approvals = {
  list: RpcState<{ approvals?: Approval[] }>;
  approvals: Approval[];
  deciding: Set<number>;
  decide: (item: Approval, decision: "allow" | "deny", message?: string) => Promise<void>;
};

export function useApprovals(): Approvals {
  const t = useText();
  const list = useRpc<{ approvals?: Approval[] }>("approvals.list", undefined, ["approvals.arrived", "approvals.closed"]);
  const [deciding, setDeciding] = useState<Set<number>>(new Set());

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

  return { list, approvals: list.data?.approvals ?? [], deciding, decide };
}
