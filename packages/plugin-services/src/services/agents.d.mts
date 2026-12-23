import type { ServiceDefinition } from "../define.mjs";
import type { AgentFocus, AgentRemoteHosts, AgentSessions, AgentUsagePrefs, AgentUsageReport, AgentUsages } from "../generated/rust.mjs";

export type {
  AgentFocus,
  AgentRemoteHosts,
  AgentReportEntry,
  AgentSessionEntry,
  AgentSessions,
  AgentUsageBalance,
  AgentUsageCredits,
  AgentUsageCreditsLeft,
  AgentUsagePrefs,
  AgentUsageReport,
  AgentUsages,
  AgentUsageWallet,
  AgentUsageWindow,
  RemoteHostStatus,
  SessionFailureReason,
} from "../generated/rust.mjs";

export type AgentsUsageParams = {
  refresh?: boolean;
};

export type AgentsUsageResult = Omit<AgentUsages, "extra"> & {
  extra?: Record<string, AgentUsageReport | null>;
  prefs?: AgentUsagePrefs;
};

export type AgentsMethods = {
  sessions(): AgentSessions;
  usage(params?: AgentsUsageParams): AgentsUsageResult;
  focus(params: { provider: string; sessionId?: string; cwd?: string; title?: string }): AgentFocus;
  remoteHosts(): AgentRemoteHosts;
};

export type AgentsChanged = {
  count: number;
  running?: number;
  waiting?: number;
  failed?: number;
};

export type AgentsEvents = { changed: AgentsChanged; activity: AgentsChanged; nextWaiting: Record<string, never> };

/** @since 0.3.11 */
export const agentsV1: ServiceDefinition<AgentsMethods, AgentsEvents, {}>;
