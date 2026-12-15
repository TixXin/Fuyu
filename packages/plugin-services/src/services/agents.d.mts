import type { ServiceDefinition } from "../define.mjs";
import type { AgentFocus, AgentRemoteHosts, AgentSessions, AgentUsageReport, AgentUsages } from "../generated/rust.mjs";

export type {
  AgentFocus,
  AgentRemoteHosts,
  AgentReportEntry,
  AgentSessionEntry,
  AgentSessions,
  AgentUsageBalance,
  AgentUsageCredits,
  AgentUsageReport,
  AgentUsages,
  AgentUsageWallet,
  AgentUsageWindow,
  RemoteHostStatus,
  SessionFailureReason,
} from "../generated/rust.mjs";

export type AgentsUsageResult = Omit<AgentUsages, "extra"> & {
  extra?: Record<string, AgentUsageReport | null>;
};

export type AgentsMethods = {
  sessions(): AgentSessions;
  usage(): AgentsUsageResult;
  focus(params: { provider: string; sessionId?: string; cwd?: string; title?: string }): AgentFocus;
  remoteHosts(): AgentRemoteHosts;
};

export type AgentsChanged = {
  count: number;
  running?: number;
  waiting?: number;
  failed?: number;
};

export type AgentsEvents = { changed: AgentsChanged; nextWaiting: Record<string, never> };

/** @since 0.3.11 */
export const agentsV1: ServiceDefinition<AgentsMethods, AgentsEvents, {}>;
