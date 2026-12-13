export interface AgentSessionEntry {
  key: string;
  provider: string;
  sessionId: string;
  title: string | null;
  cwd: string | null;
  phase: string;
  light: string;
  updatedAt: number;
  remoteHost: string | null;
  listed: boolean;
  unseen: boolean;
  compacting?: boolean;
  lastReply?: string;
  turnStartedAt?: number;
  pendingApprovals?: number;
}

export interface AgentSessionsAnswer {
  sessions: AgentSessionEntry[];
  others: { id: string; name: string; phase: string; updatedAt: number }[];
}

export interface ToolEdit {
  path: string;
  oldText?: string;
  newText?: string;
  patch?: string;
}

export interface ToolResultDetail {
  exitCode?: number;
  durationMs?: number;
  added?: number;
  removed?: number;
}

export interface ToolOutputAnswer {
  provider: string;
  sessionId: string;
  callId: string;
  found: boolean;
  output: string;
  totalBytes: number;
  truncated: boolean;
}

export type MobileApprovalDecision = "allow" | "deny" | "allowSession";

export type MobileApprovalSessionAllowKind = "commandPrefix" | "commandExact" | "path" | "tool" | "acceptEdits";

export interface MobileApprovalSessionAllow {
  id: string;
  kind: MobileApprovalSessionAllowKind;
  summary: { "zh-CN": string; en: string };
  rule?: string;
}

export interface MobileApprovalItem {
  id: number;
  kind: "permission" | "question";
  agent: string;
  sessionId: string;
  cwd: string | null;
  toolName: string;
  toolInput: unknown;
  receivedAt: number;
  remoteHost?: string;
  canDecide: boolean;
  sessionAllow?: MobileApprovalSessionAllow;
}

export interface MobileApprovalsListAnswer {
  approvals: MobileApprovalItem[];
  at: number;
}

export interface MobileApprovalDecideParams {
  id: number;
  decision: MobileApprovalDecision;
  message?: string;
  sessionAllowId?: string;
}

export interface MobileApprovalDecideAnswer {
  accepted: true;
  id: number;
  decision: MobileApprovalDecision;
}
