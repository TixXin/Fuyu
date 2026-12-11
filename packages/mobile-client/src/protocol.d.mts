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
