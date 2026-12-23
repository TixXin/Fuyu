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
  activityKind?: "reading" | "editing" | "running" | "searching" | "thinking" | "working";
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

export interface PhoneUsageCreditsLeft {
  remaining?: number;
  unlimited: boolean;
  updatedAt: number;
}

export interface PhoneUsageBalance {
  available?: boolean;
  wallets?: PhoneUsageWallet[];
  credits?: PhoneUsageCredits;
  creditsLeft?: PhoneUsageCreditsLeft;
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

export type NewSessionPermissionMode = "default" | "plan" | "acceptEdits";

export interface NewSessionDirOption {
  id: string;
  label: string;
  path: string;
}

export interface NewSessionAgentOption {
  provider: string;
  permissionModes: NewSessionPermissionMode[];
  effortOptions?: string[];
}

export interface NewSessionLimits {
  minIntervalMs: number;
  perTenMinutes: number;
  perDay: number;
  maxRunning: number;
}

export interface NewSessionOptionsAnswer {
  allowed: boolean;
  dirs?: NewSessionDirOption[];
  agents?: NewSessionAgentOption[];
  limits?: NewSessionLimits;
}

export interface NewSessionParams {
  dirId: string;
  provider: string;
  text: string;
  permissionMode?: NewSessionPermissionMode;
  effort?: string;
  clientId: string;
}

export type NewSessionErrorCode =
  | "NEW_SESSION_NOT_ALLOWED"
  | "DEVICE_NOT_ALLOWED"
  | "DIR_NOT_ALLOWED"
  | "DIR_CHANGED"
  | "DIR_GONE"
  | "DIR_NOT_TRUSTED"
  | "AGENT_NOT_ALLOWED"
  | "AGENT_NOT_INSTALLED"
  | "PERMISSION_MODE_NOT_ALLOWED"
  | "BAD_TEXT"
  | "BAD_PARAMS"
  | "RATE_LIMITED"
  | "TOO_MANY_RUNNING"
  | "SPAWN_FAILED"
  | "DESKTOP_TOO_OLD";

export type NewSessionAnswer =
  | { accepted: true; provider: string; sessionId: string; pending?: true }
  | { accepted: false; errorCode: string; message?: string; retryAfterMs?: number };

export interface NewSessionLogEntry {
  at: number;
  dirLabel: string;
  dirPath: string;
  provider: string;
  permissionMode: string;
  accepted: boolean;
  pending: boolean;
  errorCode?: string;
}

export interface NewSessionLogAnswer {
  entries: NewSessionLogEntry[];
}
