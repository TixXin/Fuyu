import { useMemo } from "react";
import { readAgentUsage, supportsAgentUsage, type AgentUsageData } from "../../core/agentUsage.ts";
import { useRpc } from "../../core/useRpc.ts";

export type AgentUsageState = {
  supported: boolean;
  data: AgentUsageData | null;
  refreshing: boolean;
  reload: () => Promise<void>;
};

export function useAgentUsage(
  online: boolean,
  about: { methods?: readonly string[] } | null | undefined,
  desktopId?: string | null,
): AgentUsageState {
  const supported = supportsAgentUsage(about);
  const rpc = useRpc<unknown>("agents.usage", undefined, ["agents.usageChanged", "agents.quotaAlert"], online && supported, desktopId);
  const data = useMemo(() => (rpc.data ? readAgentUsage(rpc.data) : null), [rpc.data]);
  return {
    supported,
    data,
    refreshing: rpc.refreshing,
    reload: rpc.reload,
  };
}
