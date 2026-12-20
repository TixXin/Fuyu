import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SessionProvider } from "../api";
import type { AgentAsk } from "../asks/askModel";
import { APPROVAL_HOTKEYS } from "./approvalShortcutText";

export { APPROVAL_HOTKEYS };

export const AGENT_APPROVAL_REQUESTED_EVENT = "agent-approval-requested";
export const AGENT_APPROVAL_CLOSED_EVENT = "agent-approval-closed";
export const PLUGIN_APPROVAL_GRANTS_CHANGED_EVENT = "agent-approval-plugin-grants-changed";

export type ApprovalGrantLevel = "deny-only" | "allow-and-deny" | "allow-session-and-deny";

export type PluginApprovalGrant = {
  pluginId: string;
  level: ApprovalGrantLevel;
  grantedAt: number;
};

export type PluginApprovalAuditOutcome = "allowed" | "denied" | "notPermitted" | "rateLimited" | "rejected";

export type PluginApprovalAuditEntry = {
  at: number;
  pluginId: string;
  approvalId: number;
  agent: string;
  toolName: string;
  decision: AgentApprovalDecision;
  outcome: PluginApprovalAuditOutcome;
  scope?: string;
};

export type AgentApprovalDecidedBy = {
  kind: "plugin";
  pluginId: string;
  displayName: string;
};

export type AgentApprovalRequest = {
  id: number;
  kind: "permission" | "question";
  agent: SessionProvider;
  sessionId: string;
  cwd: string | null;
  toolName: string;
  toolInput: unknown;
  permissionSuggestions: unknown[] | null;
  receivedAt: number;
  remoteHost?: string;
  submittedBy?: AgentApprovalSubmittedBy;
  ask?: AgentAsk;
};

export type AgentApprovalSubmittedBy = {
  pluginId: string;
  displayName: string;
};

export type AgentApprovalCloseReason = "decided" | "timeout" | "disconnected" | "handedBack" | "shutdown" | "answeredElsewhere";

export type AgentApprovalClosed = {
  id: number;
  reason: AgentApprovalCloseReason;
  decision?: "allow" | "allowSession" | "deny" | "answer";
  decidedBy?: AgentApprovalDecidedBy;
  request?: AgentApprovalRequest;
};

export type AgentApprovalDecision = "allow" | "allowSession" | "deny" | "allowAlways" | "acceptEdits" | "terminal" | "answer";

export type AgentQuestionAnswers = Record<string, string>;

export function setAgentApprovalEnabled(enabled: boolean) {
  return invoke<void>("set_agent_approval_enabled", { enabled });
}

export function decideAgentApproval(id: number, decision: AgentApprovalDecision, message?: string, answers?: AgentQuestionAnswers) {
  return invoke<void>("agent_approval_decide", { id, decision, message: message ?? null, answers: answers ?? null });
}

export function getPendingAgentApprovals() {
  return invoke<AgentApprovalRequest[]>("agent_approval_pending");
}

export function listenAgentApprovalRequested(onRequest: (request: AgentApprovalRequest) => void): Promise<UnlistenFn> {
  return listen<AgentApprovalRequest>(AGENT_APPROVAL_REQUESTED_EVENT, (event) => onRequest(event.payload));
}

export function listenAgentApprovalClosed(onClosed: (closed: AgentApprovalClosed) => void): Promise<UnlistenFn> {
  return listen<AgentApprovalClosed>(AGENT_APPROVAL_CLOSED_EVENT, (event) => onClosed(event.payload));
}

export function getPluginApprovalGrants() {
  return invoke<PluginApprovalGrant[]>("get_plugin_approval_grants");
}

export function setPluginApprovalGrant(pluginId: string, level: ApprovalGrantLevel | null) {
  return invoke<PluginApprovalGrant | null>("set_plugin_approval_grant", { pluginId, level });
}

export function getPluginApprovalAudit() {
  return invoke<PluginApprovalAuditEntry[]>("get_plugin_approval_audit");
}

export function listenPluginApprovalGrantsChanged(onChange: (grants: PluginApprovalGrant[]) => void): Promise<UnlistenFn> {
  return listen<PluginApprovalGrant[]>(PLUGIN_APPROVAL_GRANTS_CHANGED_EVENT, (event) => onChange(event.payload));
}

export const APPROVAL_HOTKEY_EVENT = "agent-approval-hotkey";

export function setAgentApprovalHotkeys(hotkeys: typeof APPROVAL_HOTKEYS) {
  return invoke<void>("set_agent_approval_hotkeys", { hotkeys });
}

export function listenAgentApprovalHotkey(onPress: (action: AgentApprovalDecision) => void) {
  return listen<{ action: AgentApprovalDecision }>(APPROVAL_HOTKEY_EVENT, ({ payload }) => onPress(payload.action));
}
