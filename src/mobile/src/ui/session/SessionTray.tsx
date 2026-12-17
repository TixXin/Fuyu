import type { LayoutChangeEvent } from "react-native";
import { View } from "react-native";
import type { ApprovalDecisionChoice, DecideOptions } from "../approvals/sessionAllow.ts";
import type { TaggedApproval } from "../approvals/taggedApprovals.ts";
import { PinnedApprovalsTray } from "./PinnedApprovalsTray.tsx";

type Props = {
  sessionKey: string;
  items: readonly TaggedApproval[];
  computerLabel: string;
  sessionTitle: string;
  deciding: ReadonlySet<string>;
  online: boolean;
  bodyHeight: number;
  onLayout: (event: LayoutChangeEvent) => void;
  onDecide: (item: TaggedApproval, decision: ApprovalDecisionChoice, options?: DecideOptions) => void;
};

export function SessionTray({ onLayout, ...tray }: Props) {
  return (
    <View onLayout={onLayout}>
      <PinnedApprovalsTray {...tray} />
    </View>
  );
}
