import { oneOf } from "./settingsLimits.ts";
import type { LegacyIslandSettings } from "./types";

export type AgentHostDisplay = "both" | "icon" | "name" | "off";
export type AgentSessionView = "focused" | "split" | "bento" | "projects" | "minimal";
export type AgentSessionSort = "status" | "recent" | "firstSeen";
export type AgentSessionGroup = "computer" | "project" | "status" | "none";
export type AgentArchiveMotion = "slide" | "dissolve";
export type AgentCardEffects = "off" | "sparkle" | "gradient" | "orbit";
export type AgentAlertStarted = "everyTurn" | "newSession" | "off" | "hidden";
export type AgentNoticeStyle = "status" | "compact" | "wings";
export type AgentNoticeNotch = "band" | "below";
export type AgentNoticeMeta = "hover" | "inline";
export type AgentNoticeScrollbar = "auto" | "always";
export type AgentNoticeClick = "window" | "page";
export type AgentNoticeStack = "peek" | "count" | "wings";
export type AgentNoticeButtonOrder = "allowRight" | "allowLeft";
export type AgentUsageSource = "claudeCode" | "codex" | "antigravity" | "cursor" | "glm" | "kimi" | "workbuddy" | "dsh" | "openrouter" | "newapi" | "sub2api";
export type AgentUsageItem = AgentUsageSource | "fiveHour" | "sevenDay" | "models";
export type AgentUsageReset = "tightest" | "each" | "off";
export type AgentUsageStyle = "number" | "bar" | "ring";
export type AgentUsageShow = "used" | "remaining";
export type AgentUsageLayout = "strip" | "chips" | "rings" | "tiles" | "lead" | "ruler" | "table";
export type AgentUsageRingStyle = "dualArc" | "multiArc" | "concentric" | "withNumber" | "hoverExpand" | "dockTray";
export type AgentEmptyStyle = "sleep" | "standby" | "recent" | "quota" | "tide" | "minimal";
export type AgentKeepAwakeScope = "mobileConnected" | "always";

export const AGENT_HOST_DISPLAYS: readonly AgentHostDisplay[] = ["both", "icon", "name", "off"];
export const AGENT_SESSION_VIEWS: readonly AgentSessionView[] = ["focused", "split", "bento", "projects", "minimal"];
export const AGENT_SESSION_SORTS: readonly AgentSessionSort[] = ["status", "recent", "firstSeen"];
export const AGENT_SESSION_GROUPS: readonly AgentSessionGroup[] = ["computer", "project", "status", "none"];
export const AGENT_ARCHIVE_MOTIONS: readonly AgentArchiveMotion[] = ["slide", "dissolve"];
export const AGENT_CARD_EFFECTS: readonly AgentCardEffects[] = ["off", "sparkle", "gradient", "orbit"];
export const AGENT_ALERT_STARTED: readonly AgentAlertStarted[] = ["everyTurn", "newSession", "off", "hidden"];
export const AGENT_NOTICE_STYLES: readonly AgentNoticeStyle[] = ["status", "compact", "wings"];
export const AGENT_NOTICE_NOTCHES: readonly AgentNoticeNotch[] = ["band", "below"];
export const AGENT_NOTICE_METAS: readonly AgentNoticeMeta[] = ["hover", "inline"];
export const AGENT_NOTICE_SCROLLBARS: readonly AgentNoticeScrollbar[] = ["auto", "always"];
export const AGENT_NOTICE_CLICKS: readonly AgentNoticeClick[] = ["window", "page"];
export const AGENT_NOTICE_STACKS: readonly AgentNoticeStack[] = ["peek", "count", "wings"];
export const AGENT_NOTICE_BUTTON_ORDERS: readonly AgentNoticeButtonOrder[] = ["allowRight", "allowLeft"];
export const AGENT_USAGE_SOURCES: readonly AgentUsageSource[] = ["claudeCode", "codex", "antigravity", "cursor", "glm", "kimi", "workbuddy", "dsh", "openrouter", "newapi", "sub2api"];
export const AGENT_USAGE_COLUMNS = ["fiveHour", "sevenDay", "models"] as const;
export const AGENT_USAGE_ITEMS: readonly AgentUsageItem[] = [...AGENT_USAGE_SOURCES, ...AGENT_USAGE_COLUMNS];
export const AGENT_USAGE_RESETS: readonly AgentUsageReset[] = ["tightest", "each", "off"];
export const AGENT_USAGE_STYLES: readonly AgentUsageStyle[] = ["number", "bar", "ring"];
export const AGENT_USAGE_SHOWS: readonly AgentUsageShow[] = ["used", "remaining"];
export const AGENT_USAGE_LAYOUTS: readonly AgentUsageLayout[] = ["strip", "chips", "rings", "tiles", "lead", "ruler", "table"];
export const AGENT_USAGE_RING_STYLES: readonly AgentUsageRingStyle[] = ["dualArc", "multiArc", "concentric", "withNumber", "hoverExpand", "dockTray"];
export const AGENT_EMPTY_STYLES: readonly AgentEmptyStyle[] = ["sleep", "standby", "recent", "quota", "tide", "minimal"];
export const AGENT_KEEP_AWAKE_SCOPES: readonly AgentKeepAwakeScope[] = ["mobileConnected", "always"];
export const AGENT_NOTICE_MESSAGE_LINES = [4, 6, 8, 12, 0] as const;
export const AGENT_NOTICE_HOVER_LINES = [12, 16, 24, 36, 0] as const;
export const AGENT_NOTICE_COMMAND_LINES = [1, 2, 3, 5] as const;
export const AGENT_NOTICE_COMPLETED_SECONDS = [0, 3, 5, 8, 15, 30] as const;
export const AGENT_NOTICE_YOUR_TURN_SECONDS = [0, 10, 15, 30] as const;
export const AGENT_NOTICE_FAILED_SECONDS = [0, 10, 30] as const;
export const AGENT_NOTICE_AFTER_HOVER_SECONDS = [1, 2, 3, 5, 8] as const;
export const AGENT_NOTICE_HOVER_MAX_SECONDS = [30, 60, 120, 0] as const;
export const AGENT_NOTICE_RECENT_LIMITS = [3, 5, 10] as const;
export const AGENT_NOTICE_MIN_WIDTH = 360;
export const AGENT_NOTICE_MAX_WIDTH = 1200;
export const AGENT_NOTICE_DEFAULT_WIDTH = 480;
export const AGENT_NOTICE_MIN_HEIGHT = 180;
export const AGENT_NOTICE_MAX_HEIGHT = 840;
export const AGENT_SESSION_HOURS = [1, 2, 6, 24] as const;
export const AGENT_REMIND_SECONDS = [0, 30, 60, 120, 300] as const;
export const AGENT_QUOTA_ALERT_PERCENTS = [0, 70, 80, 90] as const;
export const AGENT_COST_BUDGET_MAX = 100_000;

export type AgentSettingValues = {
  agentHostDisplay: AgentHostDisplay;
  agentSessionView: AgentSessionView;
  agentSessionSort: AgentSessionSort;
  agentSessionGroup: AgentSessionGroup;
  agentArchiveMotion: AgentArchiveMotion;
  agentCardEffects: AgentCardEffects;
  agentSessionHours: number;
  agentHiddenProviders: string[];
  agentHideFinished: boolean;
  agentHideClosed: boolean;
  agentOrcaSessions: boolean;
  agentShowElapsed: boolean;
  agentShowModel: boolean;
  agentShowActivity: boolean;
  agentShowUsage: boolean;
  agentUsageHidden: AgentUsageItem[];
  agentUsageTightest: boolean;
  agentUsageReset: AgentUsageReset;
  agentUsageStyle: AgentUsageStyle;
  agentUsageShow: AgentUsageShow;
  agentUsageLayout: AgentUsageLayout;
  agentUsageRingStyle: AgentUsageRingStyle;
  agentEmptyStyle: AgentEmptyStyle;
  agentExpandChildren: boolean;
  agentAlertCompleted: boolean;
  agentAlertFailed: boolean;
  agentAlertWaiting: boolean;
  agentAlertApproval: boolean;
  agentAlertQuestion: boolean;
  agentAlertStarted: AgentAlertStarted;
  agentAlertSeconds: number;
  agentRemindSeconds: number;
  agentQuotaAlertPercent: number;
  agentCostBudgetDaily: number;
  agentCostBudgetWeekly: number;
  agentNoticeStyle: AgentNoticeStyle;
  agentNoticeNotch: AgentNoticeNotch;
  agentNoticeMessageLines: number;
  agentNoticeHoverLines: number;
  agentNoticeCommandLines: number;
  agentNoticeMarkdown: boolean;
  agentNoticeMeta: AgentNoticeMeta;
  agentNoticeScrollbar: AgentNoticeScrollbar;
  agentNoticeYourTurnSeconds: number;
  agentNoticeFailedSeconds: number;
  agentNoticeHoverHold: boolean;
  agentNoticeAfterHoverSeconds: number;
  agentNoticeHoverMaxSeconds: number;
  agentNoticeWidth: number;
  agentNoticeMaxHeight: number;
  agentNoticeResizable: boolean;
  agentNoticeRememberSize: boolean;
  agentNoticeRecentBar: boolean;
  agentNoticeRecentLimit: number;
  agentNoticeClick: AgentNoticeClick;
  agentNoticeStack: AgentNoticeStack;
  agentNoticeButtonOrder: AgentNoticeButtonOrder;
  agentNoticeShortcuts: boolean;
  agentHooksAutoInstall: boolean;
  agentHooksAutoUpdate: boolean;
  agentKeepAwake: boolean;
  agentKeepAwakeScope: AgentKeepAwakeScope;
  agentKeepAwakeOnBattery: boolean;
  agentKeepAwakeDisplay: boolean;
};

export const DEFAULT_AGENT_SETTINGS: AgentSettingValues = {
  agentHostDisplay: "icon",
  agentSessionView: "focused",
  agentSessionSort: "status",
  agentSessionGroup: "computer",
  agentArchiveMotion: "dissolve",
  agentCardEffects: "sparkle",
  agentSessionHours: 24,
  agentHiddenProviders: [],
  agentHideFinished: false,
  agentHideClosed: true,
  agentOrcaSessions: true,
  agentShowElapsed: false,
  agentShowModel: true,
  agentShowActivity: true,
  agentShowUsage: true,
  agentUsageHidden: [],
  agentUsageTightest: false,
  agentUsageReset: "tightest",
  agentUsageStyle: "number",
  agentUsageShow: "used",
  agentUsageLayout: "chips",
  agentUsageRingStyle: "hoverExpand",
  agentEmptyStyle: "sleep",
  agentExpandChildren: false,
  agentAlertCompleted: true,
  agentAlertFailed: true,
  agentAlertWaiting: true,
  agentAlertApproval: true,
  agentAlertQuestion: true,
  agentAlertStarted: "off",
  agentAlertSeconds: 8,
  agentRemindSeconds: 0,
  agentQuotaAlertPercent: 80,
  agentCostBudgetDaily: 0,
  agentCostBudgetWeekly: 0,
  agentNoticeStyle: "status",
  agentNoticeNotch: "band",
  agentNoticeMessageLines: 6,
  agentNoticeHoverLines: 24,
  agentNoticeCommandLines: 3,
  agentNoticeMarkdown: true,
  agentNoticeMeta: "hover",
  agentNoticeScrollbar: "auto",
  agentNoticeYourTurnSeconds: 10,
  agentNoticeFailedSeconds: 0,
  agentNoticeHoverHold: true,
  agentNoticeAfterHoverSeconds: 3,
  agentNoticeHoverMaxSeconds: 120,
  agentNoticeWidth: AGENT_NOTICE_DEFAULT_WIDTH,
  agentNoticeMaxHeight: 0,
  agentNoticeResizable: true,
  agentNoticeRememberSize: true,
  agentNoticeRecentBar: true,
  agentNoticeRecentLimit: 5,
  agentNoticeClick: "window",
  agentNoticeStack: "peek",
  agentNoticeButtonOrder: "allowRight",
  agentNoticeShortcuts: true,
  agentHooksAutoInstall: true,
  agentHooksAutoUpdate: true,
  agentKeepAwake: true,
  agentKeepAwakeScope: "mobileConnected",
  agentKeepAwakeOnBattery: false,
  agentKeepAwakeDisplay: false,
};

export const LEGACY_AGENT_FALLBACKS = {
  agentAlertSeconds: 5,
  agentRemindSeconds: 60,
  agentAlertStarted: "everyTurn",
} as const satisfies Partial<AgentSettingValues>;

export function normalizeAgentSettings(settings: LegacyIslandSettings | null | undefined) {
  const legacyWaiting = settings?.agentAlertWaiting !== false;
  const agentAlertApproval = typeof settings?.agentAlertApproval === "boolean" ? settings.agentAlertApproval : legacyWaiting;
  const agentAlertQuestion = typeof settings?.agentAlertQuestion === "boolean" ? settings.agentAlertQuestion : legacyWaiting;
  const agentKeepAwake = settings?.agentKeepAwake !== false;
  const legacyKeepAwakeAlways = settings?.agentKeepAwake === true && settings?.agentKeepAwakeScope === undefined;
  return {
    agentHostDisplay: AGENT_HOST_DISPLAYS.includes(settings?.agentHostDisplay as AgentHostDisplay)
      ? (settings?.agentHostDisplay as AgentHostDisplay)
      : DEFAULT_AGENT_SETTINGS.agentHostDisplay,
    agentSessionView: normalizeSessionView(settings?.agentSessionView),
    agentSessionSort: oneOf(AGENT_SESSION_SORTS, settings?.agentSessionSort, DEFAULT_AGENT_SETTINGS.agentSessionSort),
    agentSessionGroup: oneOf(AGENT_SESSION_GROUPS, settings?.agentSessionGroup, DEFAULT_AGENT_SETTINGS.agentSessionGroup),
    agentArchiveMotion: oneOf(AGENT_ARCHIVE_MOTIONS, settings?.agentArchiveMotion, DEFAULT_AGENT_SETTINGS.agentArchiveMotion),
    agentCardEffects: oneOf(AGENT_CARD_EFFECTS, settings?.agentCardEffects, DEFAULT_AGENT_SETTINGS.agentCardEffects),
    agentSessionHours: oneOf(AGENT_SESSION_HOURS, settings?.agentSessionHours, DEFAULT_AGENT_SETTINGS.agentSessionHours),
    agentHiddenProviders: normalizeHiddenProviders(settings),
    agentHideFinished: settings?.agentHideFinished === true,
    agentHideClosed: settings?.agentHideClosed !== false,
    agentOrcaSessions: settings?.agentOrcaSessions !== false,
    agentHooksAutoInstall: settings?.agentHooksAutoInstall !== false,
    agentHooksAutoUpdate: settings?.agentHooksAutoUpdate !== false,
    agentKeepAwake,
    agentKeepAwakeScope: oneOf(
      AGENT_KEEP_AWAKE_SCOPES,
      settings?.agentKeepAwakeScope,
      legacyKeepAwakeAlways ? "always" : DEFAULT_AGENT_SETTINGS.agentKeepAwakeScope,
    ),
    agentKeepAwakeOnBattery: settings?.agentKeepAwakeOnBattery === true,
    agentKeepAwakeDisplay: settings?.agentKeepAwakeDisplay === true,
    agentShowElapsed: settings?.agentShowElapsed === true,
    agentShowModel: settings?.agentShowModel !== false,
    agentShowActivity: settings?.agentShowActivity !== false,
    agentShowUsage: settings?.agentShowUsage !== false,
    agentUsageHidden: normalizeUsageHidden(settings?.agentUsageHidden),
    agentUsageTightest: settings?.agentUsageTightest === true,
    agentUsageReset: oneOf(AGENT_USAGE_RESETS, settings?.agentUsageReset, DEFAULT_AGENT_SETTINGS.agentUsageReset),
    agentUsageStyle: oneOf(AGENT_USAGE_STYLES, settings?.agentUsageStyle, DEFAULT_AGENT_SETTINGS.agentUsageStyle),
    agentUsageShow: oneOf(AGENT_USAGE_SHOWS, settings?.agentUsageShow, DEFAULT_AGENT_SETTINGS.agentUsageShow),
    agentUsageLayout: oneOf(AGENT_USAGE_LAYOUTS, settings?.agentUsageLayout, DEFAULT_AGENT_SETTINGS.agentUsageLayout),
    agentUsageRingStyle: oneOf(AGENT_USAGE_RING_STYLES, settings?.agentUsageRingStyle, DEFAULT_AGENT_SETTINGS.agentUsageRingStyle),
    agentEmptyStyle: oneOf(AGENT_EMPTY_STYLES, settings?.agentEmptyStyle, DEFAULT_AGENT_SETTINGS.agentEmptyStyle),
    agentExpandChildren: settings?.agentExpandChildren === true,
    agentAlertCompleted: settings?.agentAlertCompleted !== false,
    agentAlertFailed: settings?.agentAlertFailed !== false,
    agentAlertWaiting: agentAlertApproval || agentAlertQuestion,
    agentAlertApproval,
    agentAlertQuestion,
    agentAlertStarted: oneOf(AGENT_ALERT_STARTED, settings?.agentAlertStarted, LEGACY_AGENT_FALLBACKS.agentAlertStarted),
    agentAlertSeconds: oneOf(AGENT_NOTICE_COMPLETED_SECONDS, settings?.agentAlertSeconds, LEGACY_AGENT_FALLBACKS.agentAlertSeconds),
    agentRemindSeconds: oneOf(AGENT_REMIND_SECONDS, settings?.agentRemindSeconds, LEGACY_AGENT_FALLBACKS.agentRemindSeconds),
    agentQuotaAlertPercent: oneOf(AGENT_QUOTA_ALERT_PERCENTS, settings?.agentQuotaAlertPercent, DEFAULT_AGENT_SETTINGS.agentQuotaAlertPercent),
    agentCostBudgetDaily: normalizeBudget(settings?.agentCostBudgetDaily),
    agentCostBudgetWeekly: normalizeBudget(settings?.agentCostBudgetWeekly),
    agentNoticeStyle: oneOf(AGENT_NOTICE_STYLES, settings?.agentNoticeStyle, DEFAULT_AGENT_SETTINGS.agentNoticeStyle),
    agentNoticeNotch: oneOf(AGENT_NOTICE_NOTCHES, settings?.agentNoticeNotch, DEFAULT_AGENT_SETTINGS.agentNoticeNotch),
    agentNoticeMessageLines: oneOf(AGENT_NOTICE_MESSAGE_LINES, settings?.agentNoticeMessageLines, DEFAULT_AGENT_SETTINGS.agentNoticeMessageLines),
    agentNoticeHoverLines: oneOf(AGENT_NOTICE_HOVER_LINES, settings?.agentNoticeHoverLines, DEFAULT_AGENT_SETTINGS.agentNoticeHoverLines),
    agentNoticeCommandLines: oneOf(AGENT_NOTICE_COMMAND_LINES, settings?.agentNoticeCommandLines, DEFAULT_AGENT_SETTINGS.agentNoticeCommandLines),
    agentNoticeMarkdown: settings?.agentNoticeMarkdown !== false,
    agentNoticeMeta: oneOf(AGENT_NOTICE_METAS, settings?.agentNoticeMeta, DEFAULT_AGENT_SETTINGS.agentNoticeMeta),
    agentNoticeScrollbar: oneOf(AGENT_NOTICE_SCROLLBARS, settings?.agentNoticeScrollbar, DEFAULT_AGENT_SETTINGS.agentNoticeScrollbar),
    agentNoticeYourTurnSeconds: oneOf(AGENT_NOTICE_YOUR_TURN_SECONDS, settings?.agentNoticeYourTurnSeconds, DEFAULT_AGENT_SETTINGS.agentNoticeYourTurnSeconds),
    agentNoticeFailedSeconds: oneOf(AGENT_NOTICE_FAILED_SECONDS, settings?.agentNoticeFailedSeconds, DEFAULT_AGENT_SETTINGS.agentNoticeFailedSeconds),
    agentNoticeHoverHold: settings?.agentNoticeHoverHold !== false,
    agentNoticeAfterHoverSeconds: oneOf(AGENT_NOTICE_AFTER_HOVER_SECONDS, settings?.agentNoticeAfterHoverSeconds, DEFAULT_AGENT_SETTINGS.agentNoticeAfterHoverSeconds),
    agentNoticeHoverMaxSeconds: oneOf(AGENT_NOTICE_HOVER_MAX_SECONDS, settings?.agentNoticeHoverMaxSeconds, DEFAULT_AGENT_SETTINGS.agentNoticeHoverMaxSeconds),
    agentNoticeWidth: normalizeNoticeWidth(settings?.agentNoticeWidth),
    agentNoticeMaxHeight: normalizeNoticeMaxHeight(settings?.agentNoticeMaxHeight),
    agentNoticeResizable: settings?.agentNoticeResizable !== false,
    agentNoticeRememberSize: settings?.agentNoticeRememberSize !== false,
    agentNoticeRecentBar: settings?.agentNoticeRecentBar !== false,
    agentNoticeRecentLimit: oneOf(AGENT_NOTICE_RECENT_LIMITS, settings?.agentNoticeRecentLimit, DEFAULT_AGENT_SETTINGS.agentNoticeRecentLimit),
    agentNoticeClick: oneOf(AGENT_NOTICE_CLICKS, settings?.agentNoticeClick, DEFAULT_AGENT_SETTINGS.agentNoticeClick),
    agentNoticeStack: oneOf(AGENT_NOTICE_STACKS, settings?.agentNoticeStack, DEFAULT_AGENT_SETTINGS.agentNoticeStack),
    agentNoticeButtonOrder: oneOf(AGENT_NOTICE_BUTTON_ORDERS, settings?.agentNoticeButtonOrder, DEFAULT_AGENT_SETTINGS.agentNoticeButtonOrder),
    agentNoticeShortcuts: settings?.agentNoticeShortcuts !== false,
  } satisfies Partial<AgentSettingValues>;
}

function normalizeHiddenProviders(settings: LegacyIslandSettings | null | undefined): string[] {
  const saved = settings?.agentHiddenProviders;
  if (Array.isArray(saved)) {
    return [...new Set(saved.filter((provider): provider is string => typeof provider === "string" && provider.length > 0))];
  }
  return [
    ...(settings?.agentShowClaudeCode === false ? ["claudeCode"] : []),
    ...(settings?.agentShowCodex === false ? ["codex"] : []),
  ];
}

export function normalizeBudget(saved: unknown): number {
  return typeof saved === "number" && Number.isFinite(saved) ? Math.min(AGENT_COST_BUDGET_MAX, Math.max(0, Math.round(saved))) : 0;
}

export function normalizeNoticeWidth(saved: unknown): number {
  return typeof saved === "number" && Number.isFinite(saved)
    ? Math.min(AGENT_NOTICE_MAX_WIDTH, Math.max(AGENT_NOTICE_MIN_WIDTH, Math.round(saved)))
    : AGENT_NOTICE_DEFAULT_WIDTH;
}

export function normalizeNoticeMaxHeight(saved: unknown): number {
  if (typeof saved !== "number" || !Number.isFinite(saved) || saved <= 0) return 0;
  return Math.min(AGENT_NOTICE_MAX_HEIGHT, Math.max(AGENT_NOTICE_MIN_HEIGHT, Math.round(saved)));
}

function normalizeUsageHidden(saved: unknown): AgentUsageItem[] {
  if (!Array.isArray(saved)) return [];
  return AGENT_USAGE_ITEMS.filter((item) => saved.includes(item));
}

const LEGACY_SESSION_VIEWS: Record<string, AgentSessionView> = {
  list: "focused",
  cards: "bento",
  compact: "minimal",
};

export function normalizeSessionView(saved: unknown): AgentSessionView {
  if (typeof saved === "string") {
    if (AGENT_SESSION_VIEWS.includes(saved as AgentSessionView)) return saved as AgentSessionView;
    if (saved in LEGACY_SESSION_VIEWS) return LEGACY_SESSION_VIEWS[saved];
  }
  return DEFAULT_AGENT_SETTINGS.agentSessionView;
}
