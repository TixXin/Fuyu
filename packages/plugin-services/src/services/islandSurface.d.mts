import type { ServiceDefinition } from "../define.mjs";
import type {
  IslandSurfaceBannerInput,
  IslandSurfaceBannerResult,
  IslandSurfaceBannerState,
  IslandSurfacePageRequestInput,
  IslandSurfacePageRequestResult,
  IslandSurfacePageRequestState,
  IslandSurfaceStatusInput,
  IslandSurfaceStatusResult,
  IslandSurfaceStatusStateEntry,
  IslandSurfaceWingsInput,
  IslandSurfaceWingsResult,
  IslandSurfaceWingsState,
} from "./islandSurfaceInterrupts.mjs";

export * from "./islandSurfaceInterrupts.mjs";

/** Semantic importance of a collapsed-bar line contributed by a plugin. `"elevated"` requires `island:surface-elevated` permission and user opt-in. */
export type IslandSurfaceLevel = "ambient" | "active" | "urgent" | "elevated";

/** Four arbitration lanes. `"privacy"` is reserved exclusively for L0 system/privacy indicators (80-90). */
export type IslandSurfaceLane = "background" | "active" | "elevated" | "privacy";

/** Lanes a plugin may target in `setLine`. */
export type IslandSurfacePluginLane = "background" | "active" | "elevated";

/** Lanes a plugin may target in `setGlow`. */
export type IslandSurfaceGlowLane = "active" | "elevated";

/** Preset semantic tones allowed for the notch rim / ring glow and line segments. Arbitrary colors are not accepted. */
export type IslandSurfaceGlowTone = "accent" | "success" | "warning" | "danger" | "info";

/** Contribution kinds managed by `island.surface/v1`. Internal coordination kinds (`busy`, `hint`, `page`) are derived by Fuyu and are not exposed. */
export type IslandSurfaceKind =
  | "line"
  | "glow"
  | "progress"
  | "hoverCard"
  | "reveal"
  | "hold"
  | "banner"
  | "wings"
  | "pageRequest"
  | "status"
  | "trail"
  | "sideRow"
  | "badge"
  | "tint";

/** Built-in icon glyphs available on hover preview card action buttons. */
export type IslandSurfaceActionIcon = "play" | "pause" | "next" | "open";

/** Hover preview card category for plugins. Built-in categories (`agent`, `music`, `meeting`, `todo`, `unread`, `timer`, `calendar`, `clock`) are forbidden; use `"plugin"` or `"plugin:<slug>"`. */
export type IslandSurfaceHoverCardCategory = "plugin" | `plugin:${string}`;

/** Pure-JSON segment types rendered inside a collapsed-bar line. */
export type IslandSurfaceLineSegment =
  | { kind: "text"; text: string; tone?: IslandSurfaceGlowTone }
  | { kind: "icon"; icon: string; tone?: IslandSurfaceGlowTone }
  | { kind: "progress"; value: number; label?: string }
  | { kind: "countdown"; targetAt: number; label?: string };

export type IslandSurfaceLineSegmentKind = IslandSurfaceLineSegment["kind"];

/** Reason a plugin was automatically demoted to the background lane. */
export interface IslandSurfaceDemotion {
  reason: "consecutive-dismissals";
  at: number;
  count: number;
}

export declare const ISLAND_SURFACE_LEVELS: readonly IslandSurfaceLevel[];
export declare const ISLAND_SURFACE_LANES: readonly IslandSurfaceLane[];
export declare const ISLAND_SURFACE_GLOW_TONES: readonly IslandSurfaceGlowTone[];
export declare const ISLAND_SURFACE_KINDS: readonly IslandSurfaceKind[];
export declare const ISLAND_SURFACE_ACTION_ICONS: readonly IslandSurfaceActionIcon[];
export declare const ISLAND_SURFACE_HOVER_CATEGORIES: readonly ["plugin"];
export declare const ISLAND_SURFACE_BUILTIN_HOVER_CATEGORIES: readonly string[];
export declare const ISLAND_SURFACE_SEGMENT_KINDS: readonly IslandSurfaceLineSegmentKind[];
export declare const ISLAND_SURFACE_MAX_TEXT: 64;
export declare const ISLAND_SURFACE_MAX_TITLE: 80;
export declare const ISLAND_SURFACE_MAX_SUBTITLE: 120;
export declare const ISLAND_SURFACE_MAX_BADGE: 24;
export declare const ISLAND_SURFACE_MAX_LABEL: 24;
export declare const ISLAND_SURFACE_MAX_SEGMENTS: 6;
export declare const ISLAND_SURFACE_MAX_HOLD_MS: 10000;
export declare const ISLAND_SURFACE_DEFAULT_LINE_TTL_MS: 60000;
export declare const ISLAND_SURFACE_DEFAULT_ELEVATED_LINE_TTL_MS: 30000;
export declare const ISLAND_SURFACE_DEFAULT_GLOW_TTL_MS: 15000;
export declare const ISLAND_SURFACE_DEFAULT_PROGRESS_TTL_MS: 120000;
export declare const ISLAND_SURFACE_DEFAULT_URGENT_HOVER_CARD_TTL_MS: 30000;
export declare const ISLAND_SURFACE_DEFAULT_HOLD_TTL_MS: 60000;
export declare const ISLAND_SURFACE_MAX_HOLD_TTL_MS: 300000;
export declare const ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS: 300000;
export declare const ISLAND_SURFACE_HOLD_COOLDOWN_MS: 30000;
export declare const ISLAND_SURFACE_REVEAL_COOLDOWN_MS: 30000;
export declare const ISLAND_SURFACE_TINT_COOLDOWN_MS: 30000;
export declare const ISLAND_SURFACE_DEBOUNCE_MS: 250;
export declare const ISLAND_SURFACE_ATTENTION_WINDOW_MS: 600000;
export declare const ISLAND_SURFACE_ATTENTION_MAX: 3;
export declare const ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD: 3;
export declare const ISLAND_SURFACE_LINE_PRIORITY: Readonly<Record<IslandSurfaceLevel, number>>;
export declare const ISLAND_SURFACE_GLOW_PRIORITY: Readonly<{ steady: number; pulse: number; elevatedSteady: number; elevatedPulse: number }>;
export declare const ISLAND_SURFACE_LANE_RANGE: Readonly<Record<IslandSurfacePluginLane, Readonly<{ min: number; max: number }>>>;
export declare const ISLAND_SURFACE_GLOW_LANE_RANGE: Readonly<Record<"active" | "elevated" | "privacy", Readonly<{ min: number; max: number }>>>;

export interface IslandSurfaceLineInput {
  /** Collapsed-bar text (trimmed and clamped to 64 characters). Optional when `segments` is provided. */
  text?: string;
  /** Optional preset icon token (1-32 letters, digits or `-`). */
  icon?: string;
  /** Optional structured pure-JSON segments (icons, text, progress, countdown; up to 6). */
  segments?: readonly IslandSurfaceLineSegment[];
  /** Optional command id declared under `fuyu.commands` in `package.json`, executed when clicked. */
  command?: string;
  /** Priority tier; defaults to `"active"`. Within the same lane (`"active"` covers both `"active"` and `"urgent"`), the most recently updated line wins. */
  level?: IslandSurfaceLevel;
  /** Optional explicit lane (`"background" | "active" | "elevated"`). `"elevated"` requires `island:surface-elevated`. */
  lane?: IslandSurfacePluginLane;
  /** Optional fine-grained priority within the resolved lane's range. */
  priority?: number;
  /** Drop below the notch as an elevated peek row; requires `island:surface-elevated` and user opt-in. */
  drop?: boolean;
  /** Stay visible even when collapsed-bar text is hidden; requires `island:surface-elevated` and user opt-in. */
  always?: boolean;
  /** Time-to-live in milliseconds (`1000..3600000`). Mandatory outside `"background"` (defaults to 60s active / 30s elevated). */
  ttlMs?: number;
}

export interface IslandSurfaceLineState {
  text: string;
  icon?: string;
  segments?: readonly IslandSurfaceLineSegment[];
  command?: string;
  level: IslandSurfaceLevel;
  lane: IslandSurfacePluginLane;
  priority: number;
  drop?: boolean;
  always?: boolean;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceGlowInput {
  /** Preset semantic color token for the notch glow. */
  tone: IslandSurfaceGlowTone;
  /** Whether the glow pulses instead of breathing steadily. */
  pulse?: boolean;
  /** Optional lane (`"active"` or `"elevated"`). `"elevated"` requires `island:surface-elevated` and user opt-in. */
  lane?: IslandSurfaceGlowLane;
  /** Optional fine-grained priority within the lane's range. */
  priority?: number;
  /** Time-to-live in milliseconds (`500..300000`). Mandatory; defaults to 15000 ms. */
  ttlMs?: number;
}

export interface IslandSurfaceGlowState {
  tone: IslandSurfaceGlowTone;
  pulse: boolean;
  lane: IslandSurfaceGlowLane;
  priority: number;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceProgressInput {
  /** Static normalized progress in `0..1`. Use either `value` or `startedAt` + `durationMs`. */
  value?: number;
  /** Epoch milliseconds when a live countdown / playback started. */
  startedAt?: number;
  /** Total duration in milliseconds for live progress. */
  durationMs?: number;
  /** Optional short label (clamped to 40 characters). */
  label?: string;
  /** Time-to-live in milliseconds (`1000..3600000`). Defaults to 120000 ms for static progress or `startedAt + durationMs`. */
  ttlMs?: number;
}

export interface IslandSurfaceProgressState {
  value?: number;
  startedAt?: number;
  durationMs?: number;
  label?: string;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceHoverAction {
  /** Button label (clamped to 24 characters). */
  label: string;
  /** Command id declared under `fuyu.commands` in `package.json`. */
  command: string;
  /** Optional icon glyph. */
  icon?: IslandSurfaceActionIcon;
}

export interface IslandSurfaceHoverCardInput {
  /** Card heading (clamped to 80 characters). */
  title: string;
  /** Card secondary line (clamped to 120 characters). */
  subtitle?: string;
  /** Short pill badge next to the title (clamped to 24 characters). */
  badge?: string;
  /** Plugin card category (`"plugin"` or `"plugin:<slug>"`); defaults to `"plugin"`. Built-in categories are forbidden. */
  category?: IslandSurfaceHoverCardCategory;
  /** Authorized cover image URL (raster `data:image/*` base64, plugin asset path, or `https://` matching `fuyu.network`). */
  cover?: string;
  /** Optional collapsed-item ids that bind this card as contextual hover preview. */
  chips?: string | readonly string[];
  /** Marks the card as urgent among plugin cards (never evicts built-in cards). Takes effect only with the `island:surface-elevated` permission and user opt-in, and then carries a mandatory default TTL of 30s (max 300s). Without the permission the card is still shown but not urgent (the result reports `urgent: false` and `reason: "permission-undeclared"`). */
  urgent?: boolean;
  /** Primary action button. */
  action?: IslandSurfaceHoverAction;
  /** Secondary action button. */
  secondaryAction?: IslandSurfaceHoverAction;
  /** Optional time-to-live in milliseconds (`1000..3600000`). */
  ttlMs?: number;
}

export interface IslandSurfaceHoverCardState {
  title: string;
  subtitle: string;
  badge?: string;
  category: IslandSurfaceHoverCardCategory;
  cover?: string;
  chips?: string;
  urgent: boolean;
  action?: IslandSurfaceHoverAction;
  secondaryAction?: IslandSurfaceHoverAction;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceHoldInput {
  /** Optional short reason for pausing automatic idle tucking while an activity is in progress (clamped to 64 characters). Never recalls an already-tucked island. */
  reason?: string;
  /** Mandatory time-to-live in milliseconds (`1000..300000`, default `60000`). Held time accumulates toward a 300000 ms limit that is not reset by `clear()` or reopening; it restarts only after the island has idled into its tucked state once, or after the gap between holds reaches the idle-tuck duration (default 120s). Episodes are at least 30s apart. New episodes share the 3-per-10-minute attention budget. */
  ttlMs?: number;
}

export interface IslandSurfaceHoldState {
  reason?: string;
  sessionStartedAt?: number;
  updatedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceHoldResult {
  accepted: boolean;
  reason?: "disabled" | "demoted" | "dnd" | "rate-limited" | "quota-exceeded";
  retryAfterMs?: number;
  expiresAt?: number;
  capExpiresAt?: number;
  remainingQuota?: number;
}

export interface IslandSurfaceRevealInput {
  /** Optional short reason string for diagnostics (clamped to 64 characters). */
  reason?: string;
  /** Optional duration in milliseconds to hold the island un-tucked (clamped to `0..10000`, default `4000`). */
  holdMs?: number;
  /** Request forced reveal (`reveal: "always"`, bypassing the per-plugin standard reveal toggle and island `revealOnMessage` setting). Requires `island:surface-force-reveal` permission and user opt-in (returns `{ accepted: false, reason: "disabled" }` without falling back when not enabled); still obeys `notice_pause` DND, 30s cooldown, and attention quota. */
  force?: boolean;
}

export interface IslandSurfaceRevealState {
  reason?: string;
  force?: boolean;
  holdMs: number;
  holdUntil: number;
  requestedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceRevealResult {
  accepted: boolean;
  reason?: "disabled" | "rate-limited" | "quota-exceeded" | "demoted" | "dnd";
  retryAfterMs?: number;
  holdMs?: number;
  expiresAt?: number;
  remainingQuota?: number;
}

export interface IslandSurfaceTrailInput {
  /** Preset icon token (1-32 letters, digits or `-`) for the collapsed-bar trailing button. */
  icon: string;
  /** Accessible button label / tooltip (clamped to 24 characters). */
  label: string;
  /** Command id declared under `fuyu.commands` in `package.json`, executed on click. Clicking a persistent trail button counts as normal interaction and does not refund reveal quota or reset dismissal streaks. */
  command: string;
  /** Optional lane (`"background" | "active" | "elevated"`). Only one plugin trail button is shown on the island at a time; higher lane wins, and within the same lane the first active claimant holds the slot until it clears, expires, or stops. */
  lane?: IslandSurfacePluginLane;
  /** Optional preset semantic tone (`accent`, `success`, `warning`, `danger`, `info`). Tone changes share the 30s visual change cooldown and are suppressed during DND, auto-demotion, or when the plugin's glow toggle is off. */
  tone?: IslandSurfaceGlowTone;
  /** Optional time-to-live in milliseconds (`1000..3600000`). Omit to stay active until cleared or plugin stops. */
  ttlMs?: number;
}

export interface IslandSurfaceTrailState {
  icon: string;
  label: string;
  command: string;
  lane?: IslandSurfacePluginLane;
  tone?: IslandSurfaceGlowTone;
  claimedAt?: number;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceSideRowInput {
  /** Preset icon token (1-32 letters, digits or `-`) shown in the 28px-tall side-island row. */
  icon: string;
  /** Short text shown inside the 44px-wide side-island row (clamped to 12 characters). */
  text: string;
  /** Optional accessible label / tooltip (clamped to 40 characters). */
  label?: string;
  /** Optional command id declared under `fuyu.commands` in `package.json`; when omitted, clicking opens the plugin's own island page if present. Clicking a persistent side row counts as normal interaction and does not refund reveal quota. */
  command?: string;
  /** Optional preset semantic tone (`accent`, `success`, `warning`, `danger`, `info`). Tone changes share the 30s visual change cooldown and are suppressed during DND, auto-demotion, or when the plugin's glow toggle is off. */
  tone?: IslandSurfaceGlowTone;
  /** Optional time-to-live in milliseconds (`1000..3600000`). Omit to stay active until cleared or plugin stops. */
  ttlMs?: number;
}

export interface IslandSurfaceSideRowState {
  icon: string;
  text: string;
  label?: string;
  command?: string;
  tone?: IslandSurfaceGlowTone;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceBadgeInput {
  /** Id of an `island.page/v1` page owned by the calling plugin. Built-in pages (e.g. `settings`, `todo`) and other plugins' pages are rejected with `forbidden`. If the plugin just started/restarted before the island window synced its pages, the badge is staged (`pending: true`) and verified once synced. */
  page: string;
  /** Optional short badge text or count (clamped to 6 characters). Omit to show a dot indicator. */
  text?: string;
  /** Optional accessible label / tooltip (clamped to 40 characters). */
  label?: string;
  /** Optional preset semantic tone (`accent`, `success`, `warning`, `danger`, `info`). Tone changes share the 30s visual change cooldown and are suppressed during DND, auto-demotion, or when the plugin's glow toggle is off. */
  tone?: IslandSurfaceGlowTone;
  /** Optional time-to-live in milliseconds (`1000..3600000`). Omit to stay active until cleared or plugin stops. */
  ttlMs?: number;
}

export interface IslandSurfaceBadgeState {
  page: string;
  text?: string;
  label?: string;
  tone?: IslandSurfaceGlowTone;
  pending?: boolean;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceTintInput {
  /** Single hex tint color (`#RGB` or `#RRGGBB`). Fuyu computes and enforces readable text and control contrast across light, dark, and liquid-glass themes; arbitrary CSS classes or variables are forbidden. Color/strength changes are rate-limited to once every 30s per plugin, disabled during DND/auto-demotion or when glow/motion switches are off, and always yield to built-in tints (such as music cover color). */
  color: string;
  /** Optional tint strength in `0..1` (default `0.24`, further clamped by Fuyu to preserve contrast). */
  strength?: number;
  /** Optional lane (`"background" | "active" | "elevated"`). Only one plugin tint is active on the island at a time; higher lane wins, and within the same lane the first active claimant holds the slot until it clears, expires, or stops. */
  lane?: IslandSurfacePluginLane;
  /** Optional time-to-live in milliseconds (`1000..3600000`). Omit to stay active until cleared or plugin stops. */
  ttlMs?: number;
}

export interface IslandSurfaceTintState {
  color: string;
  strength: number;
  lane?: IslandSurfacePluginLane;
  claimedAt?: number;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceClearInput {
  /** Kinds to clear; omit to clear every contribution owned by the calling plugin. */
  kinds?: readonly IslandSurfaceKind[];
}

export interface IslandSurfacePluginState {
  plugin: string;
  line: IslandSurfaceLineState | null;
  glow: IslandSurfaceGlowState | null;
  progress: IslandSurfaceProgressState | null;
  hoverCard: IslandSurfaceHoverCardState | null;
  reveal: IslandSurfaceRevealState | null;
  hold: IslandSurfaceHoldState | null;
  banner?: IslandSurfaceBannerState | null;
  wings?: IslandSurfaceWingsState | null;
  pageRequest?: IslandSurfacePageRequestState | null;
  status?: IslandSurfaceStatusStateEntry | null;
  trail?: IslandSurfaceTrailState | null;
  sideRow?: IslandSurfaceSideRowState | null;
  badge?: IslandSurfaceBadgeState | null;
  tint?: IslandSurfaceTintState | null;
  demotion: IslandSurfaceDemotion | null;
}

export interface IslandSurfaceSnapshot {
  plugins: IslandSurfacePluginState[];
  demotions: Readonly<Record<string, IslandSurfaceDemotion>>;
  dnd: boolean;
  at: number;
}

export interface IslandSurfacePluginPolicy {
  surface?: boolean;
  glow?: boolean;
  reveal?: boolean;
  hold?: boolean;
  elevated?: boolean;
  forceReveal?: boolean;
  urgentPage?: boolean;
  status?: boolean;
}

export interface IslandSurfacePolicyInput {
  allowReveal?: boolean;
  defaultReveal?: boolean;
  allowTint?: boolean;
  dnd?: boolean;
  plugins?: Readonly<Record<string, IslandSurfacePluginPolicy>>;
  demotions?: Readonly<Record<string, IslandSurfaceDemotion>>;
  /** Set by Fuyu's island window when it tucked itself after being idle; releases the hold cooldown that follows a hold which reached its continuous limit. */
  idleTucked?: boolean;
  /** Set by Fuyu's island window: the configured idle-tuck duration in milliseconds, used to decide when a hold run restarts. */
  idleTuckMs?: number;
  /** Set by Fuyu's island window: map of plugin id to owned `island.page/v1` page ids for `setBadge` and `requestPage` authorization. */
  ownedPages?: Readonly<Record<string, readonly string[]>>;
}

export interface IslandSurfaceFeedbackInput {
  plugin: string;
  kind: "action" | "interact" | "dismiss";
  target?: "reveal" | "banner" | "pageRequest";
}

export interface IslandSurfaceRestoreInput {
  plugin: string;
}

export type IslandSurfaceMethods = {
  /** Sets the calling plugin's collapsed-bar main line contribution. */
  setLine(params: IslandSurfaceLineInput): {
    accepted: true;
    lane: IslandSurfacePluginLane;
    priority: number;
    text: string;
    expiresAt: number | null;
    demoted?: boolean;
  };
  /** Sets the calling plugin's notch rim / ring glow contribution using a preset semantic tone. */
  setGlow(params: IslandSurfaceGlowInput): {
    accepted: boolean;
    reason?: "demoted" | "dnd";
    lane?: IslandSurfaceGlowLane;
    priority?: number;
    tone?: IslandSurfaceGlowTone;
    pulse?: boolean;
    expiresAt?: number | null;
  };
  /** Sets the calling plugin's progress ring contribution. */
  setProgress(params: IslandSurfaceProgressInput): { accepted: true; expiresAt: number | null };
  /** Sets the calling plugin's hover preview card contribution. */
  setHoverCard(params: IslandSurfaceHoverCardInput): { accepted: true; expiresAt: number | null; urgent: boolean; reason?: "permission-undeclared" };
  /** Sets an independent in-progress hold state with mandatory TTL to keep the island un-tucked while work is active. */
  setHold(params?: IslandSurfaceHoldInput): IslandSurfaceHoldResult;
  /** Requests a rate-limited, quota-governed, user-controlled reveal / brief hold of a tucked island. */
  requestReveal(params?: IslandSurfaceRevealInput): IslandSurfaceRevealResult;
  /** Sets a single collapsed-bar trailing icon button bound to a declared `fuyu.commands` command. */
  setTrail(params: IslandSurfaceTrailInput): {
    accepted: boolean;
    reason?: "rate-limited";
    retryAfterMs?: number;
    icon?: string;
    label?: string;
    command?: string;
    lane?: IslandSurfacePluginLane;
    tone?: IslandSurfaceGlowTone;
    queued?: boolean;
    holder?: string;
    expiresAt?: number | null;
  };
  /** Sets a fixed-height (28px) side-island row with an icon, short text, and optional declared command. */
  setSideRow(params: IslandSurfaceSideRowInput): {
    accepted: boolean;
    reason?: "rate-limited";
    retryAfterMs?: number;
    icon?: string;
    text?: string;
    label?: string;
    command?: string;
    tone?: IslandSurfaceGlowTone;
    expiresAt?: number | null;
  };
  /** Marks one of the calling plugin's own `island.page/v1` header tabs with a dot or short badge. */
  setBadge(params: IslandSurfaceBadgeInput): {
    accepted: boolean;
    reason?: "rate-limited";
    retryAfterMs?: number;
    page?: string;
    text?: string;
    label?: string;
    tone?: IslandSurfaceGlowTone;
    pending?: boolean;
    expiresAt?: number | null;
  };
  /** Applies a single-color tint to the island shell with automatic contrast enforcement (arbitrary CSS classes/variables are rejected). */
  setTint(params: IslandSurfaceTintInput): {
    accepted: boolean;
    reason?: "dnd" | "demoted" | "disabled" | "rate-limited";
    retryAfterMs?: number;
    color?: string;
    strength?: number;
    lane?: IslandSurfacePluginLane;
    queued?: boolean;
    holder?: string;
    expiresAt?: number | null;
  };
  /** Clears all or specific surface contributions belonging to the calling plugin. */
  clear(params?: IslandSurfaceClearInput): { cleared: true };
  /** Returns the calling plugin's own active surface contributions (Fuyu's own windows receive all plugins and global DND state). */
  snapshot(): IslandSurfaceSnapshot;
  /** Only Fuyu's own app windows may sync user surface preferences and DND state; plugins receive `forbidden`. */
  setPolicy(params: IslandSurfacePolicyInput): { ok: true };
  /** Only Fuyu's own app windows may report button clicks (quota refund) or direct dismissals (demotion); plugins receive `forbidden`. */
  reportFeedback(params: IslandSurfaceFeedbackInput): { ok: true; demoted: boolean; demotion: IslandSurfaceDemotion | null };
  /** Only Fuyu's own app windows may manually restore a demoted plugin back to normal lane eligibility; plugins receive `forbidden`. */
  restorePlugin(params: IslandSurfaceRestoreInput): { ok: true; restored: boolean };
  /** Shows a unified banner (merging notice, preview and summary with 3 fixed `grow` tiers and up to 2 command actions), subject to attention quota and DND. */
  showBanner(params: IslandSurfaceBannerInput): IslandSurfaceBannerResult;
  /** Flashes short left/right notch wing indicators with a hard 2-second auto-retract ceiling. */
  flashWings(params: IslandSurfaceWingsInput): IslandSurfaceWingsResult;
  /** Requests expanding one of the calling plugin's own island pages; urgent expansion requires `island:surface-urgent-page` permission and user opt-in. */
  requestPage(params?: IslandSurfacePageRequestInput): IslandSurfacePageRequestResult;
  /** Participates in single-slot global island status light arbitration; requires `island:surface-status` permission and user opt-in. */
  setStatus(params: IslandSurfaceStatusInput): IslandSurfaceStatusResult;
};

export type IslandSurfaceEvents = {
  /** Fired (debounced per plugin) whenever active surface contributions change. */
  changed: IslandSurfaceSnapshot;
};

/** @since 0.3.18-beta.1 */
export declare const islandSurfaceV1: ServiceDefinition<IslandSurfaceMethods, IslandSurfaceEvents, Record<never, never>>;
