import { useMemo, useRef, useState } from "react";
import { Alert } from "react-native";
import { biometricApproval } from "../../core/biometricAuth.ts";
import { connection, errorCode } from "../../core/connection.ts";
import { useFleetRpc } from "../../core/useFleetRpc.ts";
import { errorKey, useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import type { Approval } from "./ApprovalCard.tsx";
import { wrapDecideWithBiometric } from "./biometricGate.ts";
import { approvalErrorKey, buildDecideRequest, type ApprovalDecisionChoice, type DecideOptions } from "./sessionAllow.ts";
import { tagApprovals, type TaggedApproval } from "./taggedApprovals.ts";

export type Approvals = {
  list: {
    data: Approval[] | null;
    byDesktop: Record<string, { approvals?: Approval[] }>;
    failed: Record<string, string>;
    loading: Record<string, boolean>;
    timedOut: Record<string, boolean>;
    refreshing: boolean;
    reload: () => Promise<void>;
  };
  approvals: TaggedApproval[];
  deciding: Set<string>;
  decide: (item: TaggedApproval, decision: ApprovalDecisionChoice, options?: DecideOptions) => Promise<void>;
};

export function useApprovals(): Approvals {
  const t = useText();
  const fleet = useFleetRpc<{ approvals?: Approval[] }>("approvals.list", ["approvals.arrived", "approvals.closed"]);
  const [deciding, setDeciding] = useState<Set<string>>(new Set());
  const { computers, demo } = useConnection();
  const approvals = useMemo(() => tagApprovals(fleet.byDesktop, new Set(computers.filter((item) => item.state === "online").map((item) => item.id))), [fleet.byDesktop, computers]);
  const approvalsRef = useRef(approvals);
  approvalsRef.current = approvals;
  const demoRef = useRef(demo);
  demoRef.current = demo;
  const known = Object.keys(fleet.byDesktop).length > 0;

  const runDecide = async (item: TaggedApproval, decision: ApprovalDecisionChoice, options?: DecideOptions) => {
    const client = connection.rpcFor(item.desktopId);
    if (!client) return;
    const live = decision === "allowSession" || decision === "answer" ? approvalsRef.current.find((entry) => entry.key === item.key) : item;
    const built = buildDecideRequest(live, decision, options);
    if (!built.ok) {
      Alert.alert(t("approvalFailed"), t(built.errorKey));
      return;
    }
    setDeciding((current) => new Set(current).add(item.key));
    try {
      await client.request("approvals.decide", built.payload);
      await fleet.reload();
    } catch (failure) {
      const code = errorCode(failure);
      const key = approvalErrorKey(code, decision) ?? errorKey(code);
      Alert.alert(t("approvalFailed"), key ? t(key) : undefined);
    } finally {
      setDeciding((current) => {
        const next = new Set(current);
        next.delete(item.key);
        return next;
      });
    }
  };

  const decide = wrapDecideWithBiometric({
    decide: runDecide,
    isEnabled: () => biometricApproval.hasModule() && biometricApproval.isEnabled(),
    isDemo: () => demoRef.current,
    isGraceValid: () => biometricApproval.isGraceValid(),
    markVerified: () => biometricApproval.markVerified(),
    authenticate: (_target, decision) =>
      biometricApproval.authenticate(t(decision === "answer" ? "biometricPromptAnswer" : "biometricPromptApprove"), t("cancel")),
    isStillCurrent: (target) =>
      approvalsRef.current.some((entry) => entry.key === target.key && entry.id === target.id && entry.desktopId === target.desktopId),
  });

  return {
    list: {
      data: known ? approvals : null,
      byDesktop: fleet.byDesktop,
      failed: fleet.failed,
      loading: fleet.loading,
      timedOut: fleet.timedOut,
      refreshing: fleet.refreshing,
      reload: fleet.reload,
    },
    approvals,
    deciding,
    decide,
  };
}
