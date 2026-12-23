export type UsageWindow = {
  name: string;
  used: number;
  resetsAt: number | null;
};

export type ResetCredit = {
  id: string;
  remaining: number;
  total: number;
  expiresAt: number | null;
  redeemUrl: string | null;
};

export type AgentUsage = {
  updatedAt: number | null;
  fiveHour: UsageWindow | null;
  sevenDay: UsageWindow | null;
  models: UsageWindow[];
  plan: string | null;
  source?: "hud" | "statusline" | "api" | "magpie" | "codex" | "glm" | "kimi" | "antigravity" | "antigravityCloud" | "cursor";
  error?: AgentUsageError | null;
  resetCredits?: ResetCredit[];
};

export type AgentUsageErrorKind =
  | "noCredentials"
  | "tokenExpired"
  | "loginRequired"
  | "forbidden"
  | "rateLimited"
  | "noProxy"
  | "network"
  | "http"
  | "invalidResponse"
  | "endpointChanged"
  | "noSessions"
  | "customEndpoint";

export type AgentUsageError = { kind: AgentUsageErrorKind; message: string };

export type HoverProviderId = "workbuddy" | "dsh";

export type RelayProviderId = "openrouter" | "newapi" | "sub2api";

export type WorkbuddyCredits = {
  today: number;
  sevenDay: number;
  total: number;
  totalTokens: number;
  sessions: number;
};

export type DshWallet = {
  currency: string;
  total: string;
  toppedUp: string;
  granted: string;
};

export type WorkbuddyEdition = "cn" | "ai";

export type HoverUsage = {
  provider: HoverProviderId | RelayProviderId;
  updatedAt: number | null;
  source: string | null;
  available: boolean | null;
  credits: WorkbuddyCredits | null;
  wallets: DshWallet[];
  plan?: string | null;
  editions?: readonly WorkbuddyEdition[];
  error: AgentUsageError | null;
};

export type CostTotals = {
  fiveHour: number;
  blockStart: number | null;
  blockEnd: number | null;
  today: number;
  week: number;
  unpriced: string[];
};

export type CostBreakdownItem = {
  key: string;
  label: string;
  path?: string | null;
  today: number;
  week: number;
};

export type CostBreakdown = {
  byProject: CostBreakdownItem[];
  byModel: CostBreakdownItem[];
};

export type AgentCost = {
  claude: CostTotals;
  codex: CostTotals;
  breakdown?: CostBreakdown;
  dayStart: number;
  weekStart: number;
  readAt: number;
  pricesUpdatedAt: number | null;
};
