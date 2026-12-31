import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { AgentSettingValues } from "../agentSettings";
import type { AgentSessionSummary } from "../api";
import type { KeepAwakeSnapshot } from "../keep-awake/api";
import type { KeepAwakeManualOption } from "../keep-awake/model";
import type { QuotaAlert } from "../quotaAlerts";
import type { ResetFeedSnapshot } from "../reset-feed/api";
import type { AgentSession } from "../session";
import type { useIslandAgentAlerts } from "../useIslandAgentAlerts";
import type { useIslandAgents } from "../useIslandAgents";

type Agents = ReturnType<typeof useIslandAgents>;
type Alerts = ReturnType<typeof useIslandAgentAlerts>;

export type AgentPage = {
  sessions: Agents["listedAgentSessions"];
  unseen: Agents["unseenAgentSessions"];
  removal: Agents["agentRemoval"];
  usages: Agents["agentUsages"];
  refreshWorkbuddy?: () => void;
  refreshingWorkbuddy?: boolean;
  officialResetFeed: ResetFeedSnapshot | null;
  alerted: Alerts["alertedSession"];
  alertedStack: Alerts["alertedStack"];
  recentNotices: Alerts["recentNotices"];
  recallRecent: Alerts["recallRecent"];
  dismissRecent: Alerts["dismissRecent"];
  clearRecent: Alerts["clearRecent"];
  approvals: Alerts["approvals"];
};

export type AgentShell = {
  sessions: readonly AgentSessionSummary[];
  listed: AgentSessionSummary[];
  unseenKeys: ReadonlySet<string>;
  activeCount: number;
  named: AgentSession | null;
  interjection: AgentSession | null;
  activity: Agents["agentActivity"];
};

export type AgentArrange = {
  view: AgentSettingValues["agentSessionView"];
  sort: AgentSettingValues["agentSessionSort"];
  group: AgentSettingValues["agentSessionGroup"];
  onChange: (patch: Partial<AgentSettingValues>) => void;
};

export type AgentKeepAwake = {
  snapshot: KeepAwakeSnapshot;
  now: number;
  autoEnabled: boolean;
  keepDisplay: boolean;
  onManualChange: (option: KeepAwakeManualOption) => void;
  onToggleAuto: (next: boolean) => void;
  onToggleDisplay: (next: boolean) => void;
};

export const agentArrange = createRunnerStore<AgentArrange | null>(null);
export const agentKeepAwake = createRunnerStore<AgentKeepAwake | null>(null);
export const agentPage = createRunnerStore<AgentPage | null>(null);
export const quotaAlertState = createRunnerStore<QuotaAlert | null>(null);
export const agentLine = createRunnerStore<AgentSession | null>(null);
export const agentShell = createRunnerStore<AgentShell>({ sessions: [], listed: [], unseenKeys: new Set(), activeCount: 0, named: null, interjection: null, activity: [] });
