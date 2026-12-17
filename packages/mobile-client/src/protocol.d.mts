export interface DesktopAboutAnswer {
  name: string;
  protocol: number;
  desktopVersion?: string;
  bridgeVersion?: string;
  controlAllowed: boolean;
  keepAwake: boolean;
  keepAwakeActive?: boolean;
  methods: string[];
  features?: string[];
}

export type SessionFailureReason = "quota" | "rateLimit" | "network" | "stopped" | "other";

export interface WakeTarget {
  mac: string;
  broadcast: string;
}

export interface DesktopKeepAwakeEvent {
  active: boolean;
  agentActive?: boolean;
  manualActive?: boolean;
}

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
  failureReason?: SessionFailureReason;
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

export type MobileApprovalDecision = "allow" | "deny" | "allowSession" | "answer";

export type MobileApprovalSessionAllowKind = "commandPrefix" | "commandExact" | "path" | "tool" | "acceptEdits";

export interface MobileApprovalQuestionOption {
  label: string;
  description?: string;
}

export interface MobileApprovalQuestion {
  question: string;
  header?: string;
  multiSelect: boolean;
  allowCustom: boolean;
  options: MobileApprovalQuestionOption[];
}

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
  questions?: MobileApprovalQuestion[];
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
  answers?: Record<string, string>;
}

export interface MobileApprovalDecideAnswer {
  accepted: true;
  id: number;
  decision: MobileApprovalDecision;
}

export type AgentSlashCommandSource = "builtin" | "project" | "user";

export interface AgentSlashCommand {
  name: string;
  description: string;
  descriptions?: { "zh-CN": string; en: string };
  source?: AgentSlashCommandSource;
}

export interface AgentSlashCommandsAnswer {
  provider: string;
  sessionId: string;
  commands: AgentSlashCommand[];
}

export type GitFileStatus = "modified" | "added" | "deleted" | "renamed" | "copied" | "untracked" | "unmerged";

export type GitDiffReason = "sensitive" | "binary" | "too-large" | "not-changed" | "not-repo" | "not-found";

export interface GitChangedFile {
  path: string;
  oldPath?: string;
  status: GitFileStatus;
  staged?: boolean;
  unstaged?: boolean;
  added: number | null;
  removed: number | null;
  binary?: boolean;
  sensitive?: boolean;
  tooLarge?: boolean;
  sizeBytes?: number;
}

export interface SessionGitStatusAnswer {
  provider: string;
  sessionId: string;
  isGitRepo: boolean;
  branch?: string;
  detached?: boolean;
  files: GitChangedFile[];
  totalFiles: number;
  truncated?: boolean;
  totalAdded: number;
  totalRemoved: number;
}

export interface GitDiffLine {
  kind: "add" | "del" | "context" | "hunk" | "meta";
  text: string;
  oldLine?: number;
  newLine?: number;
}

export interface SessionGitDiffAnswer {
  provider: string;
  sessionId: string;
  path: string;
  status?: GitFileStatus;
  added?: number | null;
  removed?: number | null;
  blocked?: GitDiffReason;
  lines: GitDiffLine[];
  cursor: number;
  nextCursor: number | null;
  hasMore: boolean;
  totalLines: number;
  truncated?: boolean;
  sizeBytes?: number;
}

export interface PhoneUsageWindow {
  name: string;
  used: number;
  resetsAt: number | null;
}

export interface PhoneUsageWallet {
  currency: string;
  total: string;
  toppedUp?: string;
  granted?: string;
}

export interface PhoneUsageCredits {
  today: number;
  sevenDay: number;
  total: number;
  totalTokens: number;
  sessions: number;
}

export interface PhoneUsageBalance {
  available?: boolean;
  wallets?: PhoneUsageWallet[];
  credits?: PhoneUsageCredits;
}

export interface PhoneUsagePrefs {
  warnPercent: number;
  show: "used" | "remaining";
  hidden?: string[];
  codexOfficialUsage?: boolean;
}

export interface PhoneAgentUsage {
  provider: string;
  updatedAt: number | null;
  fiveHour: PhoneUsageWindow | null;
  sevenDay: PhoneUsageWindow | null;
  models?: PhoneUsageWindow[];
  balance?: PhoneUsageBalance;
  plan?: string;
  stale?: boolean;
  staleReason?: string;
  error?: string;
}

export interface PhoneUsageAnswer {
  agents: PhoneAgentUsage[];
  readAt: number;
  prefs?: PhoneUsagePrefs;
}

export interface AgentsUsageChangedEvent {
  readAt: number;
}

export type QuotaAlertLevel = "low" | "exhausted";
export type QuotaWindowKind = "fiveHour" | "sevenDay" | "model";

export interface QuotaAlertEvent {
  provider: string;
  level: QuotaAlertLevel;
  window: QuotaWindowKind;
  windowName?: string;
  used: number;
  resetsAt: number | null;
  at: number;
}
