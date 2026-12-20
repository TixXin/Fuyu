import type { IslandSurfaceGlowTone } from "./islandSurface.mjs";

/** Fixed banner growth tiers; arbitrary pixel dimensions are rejected. */
export type IslandSurfaceBannerGrow = "compact" | "medium" | "large";

/** Action button tone inside a unified banner. */
export type IslandSurfaceBannerActionTone = "default" | "primary" | "danger";

/** Single-slot global island status light states. */
export type IslandSurfaceStatusState = "idle" | "running" | "waiting" | "attention";

export declare const ISLAND_SURFACE_BANNER_GROWS: readonly IslandSurfaceBannerGrow[];
export declare const ISLAND_SURFACE_BANNER_ACTION_TONES: readonly IslandSurfaceBannerActionTone[];
export declare const ISLAND_SURFACE_STATUS_STATES: readonly IslandSurfaceStatusState[];
export declare const ISLAND_SURFACE_MAX_BANNER_ACTIONS: 2;
export declare const ISLAND_SURFACE_DEFAULT_BANNER_TTL_MS: 5000;
export declare const ISLAND_SURFACE_MAX_BANNER_TTL_MS: 15000;
export declare const ISLAND_SURFACE_DEFAULT_WINGS_TTL_MS: 1500;
export declare const ISLAND_SURFACE_MAX_WINGS_TTL_MS: 2000;
export declare const ISLAND_SURFACE_WINGS_COOLDOWN_MS: 30000;
export declare const ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS: 10000;
export declare const ISLAND_SURFACE_FORBIDDEN_INTERRUPT_ICONS: readonly string[];
export declare const ISLAND_SURFACE_DEFAULT_PAGE_REQUEST_TTL_MS: 10000;
export declare const ISLAND_SURFACE_MAX_PAGE_REQUEST_TTL_MS: 30000;
export declare const ISLAND_SURFACE_DEFAULT_STATUS_TTL_MS: 60000;
export declare const ISLAND_SURFACE_MAX_STATUS_TTL_MS: 300000;

export interface IslandSurfaceBannerAction {
  /** Optional button identifier (clamped to 32 characters). */
  id?: string;
  /** Button label (clamped to 24 characters). */
  label: string;
  /** Command id declared under `fuyu.commands` in `package.json`. */
  command: string;
  /** Visual emphasis for the button. */
  tone?: IslandSurfaceBannerActionTone;
}

export interface IslandSurfaceBannerInput {
  /** Optional banner identifier (clamped to 48 characters). */
  id?: string;
  /** Banner heading (clamped to 64 characters). */
  title: string;
  /** Optional secondary body text (clamped to 140 characters). */
  body?: string;
  /** Optional preset icon token (1-32 letters, digits or `-`). */
  icon?: string;
  /** Preset semantic accent tone. */
  tone?: IslandSurfaceGlowTone;
  /** Optional growth tier (`"compact"`, `"medium"`, or `"large"`); defaults to `"compact"`. */
  grow?: IslandSurfaceBannerGrow;
  /** At most 2 action buttons bound to commands declared under `fuyu.commands`. */
  actions?: readonly IslandSurfaceBannerAction[];
  /** Mandatory time-to-live in milliseconds (`1000..15000`, default `5000`). */
  ttlMs?: number;
}

export interface IslandSurfaceBannerState {
  id: string;
  title: string;
  body?: string;
  icon?: string;
  tone: IslandSurfaceGlowTone;
  grow: IslandSurfaceBannerGrow;
  actions: readonly Required<IslandSurfaceBannerAction>[];
  updatedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceBannerResult {
  accepted: boolean;
  reason?: "disabled" | "demoted" | "dnd" | "quota-exceeded";
  retryAfterMs?: number;
  id?: string;
  grow?: IslandSurfaceBannerGrow;
  expiresAt?: number;
  remainingQuota?: number;
}

export interface IslandSurfaceWingSlot {
  /** Optional preset icon token (1-32 letters, digits or `-`). */
  icon?: string;
  /** Optional short text or numeric reading (clamped to 16 characters). */
  text?: string;
  /** Optional preset semantic tone. */
  tone?: IslandSurfaceGlowTone;
}

export interface IslandSurfaceWingsInput {
  /** Left notch wing content (at least `left` or `right` must be provided). */
  left?: IslandSurfaceWingSlot;
  /** Right notch wing content. */
  right?: IslandSurfaceWingSlot;
  /** Optional short accessible label / fallback title on non-notch screens (clamped to 48 characters). */
  label?: string;
  /** Auto-retract duration in milliseconds (`300..2000`, default `1500`, hard capped at 2 seconds). */
  ttlMs?: number;
}

export interface IslandSurfaceWingsState {
  left?: IslandSurfaceWingSlot;
  right?: IslandSurfaceWingSlot;
  label?: string;
  updatedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceWingsResult {
  accepted: boolean;
  reason?: "disabled" | "demoted" | "dnd" | "rate-limited" | "quota-exceeded";
  retryAfterMs?: number;
  ttlMs?: number;
  expiresAt?: number;
  remainingQuota?: number;
}

export interface IslandSurfacePageRequestInput {
  /** Target island page id owned by the calling plugin. Opening built-in or other plugins' pages throws `forbidden`. */
  page?: string;
  /** Urgent popup expansion; requires `island:surface-urgent-page` permission, user opt-in, and attention quota. Non-urgent requests do not auto-expand a collapsed island; they mark the page as pending attention within TTL. */
  urgent?: boolean;
  /** Optional short reason shown in the popup header (clamped to 64 characters). */
  reason?: string;
  /** Mandatory time-to-live in milliseconds (`1000..30000`, default `10000`). */
  ttlMs?: number;
}

export interface IslandSurfacePageRequestState {
  page: string;
  urgent: boolean;
  pending?: boolean;
  reason?: string;
  updatedAt: number;
  expiresAt: number;
}

export interface IslandSurfacePageRequestResult {
  accepted: boolean;
  reason?: "disabled" | "demoted" | "dnd" | "quota-exceeded";
  retryAfterMs?: number;
  page?: string;
  urgent?: boolean;
  pending?: boolean;
  expiresAt?: number;
  remainingQuota?: number;
}

export interface IslandSurfaceStatusInput {
  /** Semantic status light state (`"idle" | "running" | "waiting" | "attention"`). State transitions are rate-limited to at most once every 10 seconds per plugin. */
  state: IslandSurfaceStatusState;
  /** Short accessible status description (clamped to 48 characters). Always displayed with the plugin's origin prefix. */
  label: string;
  /** Optional priority within `1..79` for single-slot arbitration (L0 privacy indicators remain above 79). Same-tier/priority ties are first-come. */
  priority?: number;
  /** Optional blink request. Takes effect only when `"island:surface-elevated"` is declared and the user has enabled high-priority display; otherwise rendered steady. */
  blink?: boolean;
  /** Mandatory time-to-live in milliseconds (`1000..300000`, default `60000`). Released automatically when the plugin stops. */
  ttlMs?: number;
}

export interface IslandSurfaceStatusStateEntry {
  state: IslandSurfaceStatusState;
  label: string;
  priority: number;
  blink?: boolean;
  claimedAt?: number;
  updatedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceStatusResult {
  accepted: boolean;
  reason?: "disabled" | "demoted" | "dnd" | "rate-limited";
  retryAfterMs?: number;
  state?: IslandSurfaceStatusState;
  label?: string;
  priority?: number;
  blink?: boolean;
  blinkReason?: "permission-undeclared";
  expiresAt?: number;
  active?: boolean;
  winner?: string | null;
}
