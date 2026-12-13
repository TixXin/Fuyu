import type { ServiceDefinition } from "../define.mjs";

/** Semantic importance of a collapsed-bar line contributed by a plugin. Always ranked below system alerts, meetings and agent interjections. */
export type IslandSurfaceLevel = "ambient" | "active" | "urgent";

/** Preset semantic tones allowed for the notch rim / ring glow. Arbitrary colors are not accepted. */
export type IslandSurfaceGlowTone = "accent" | "success" | "warning" | "danger" | "info";

/** Contribution kinds managed by `island.surface/v1`. */
export type IslandSurfaceKind = "line" | "glow" | "progress" | "hoverCard" | "reveal";

/** Built-in icon glyphs available on hover preview card action buttons. */
export type IslandSurfaceActionIcon = "play" | "pause" | "next" | "open";

export declare const ISLAND_SURFACE_LEVELS: readonly IslandSurfaceLevel[];
export declare const ISLAND_SURFACE_GLOW_TONES: readonly IslandSurfaceGlowTone[];
export declare const ISLAND_SURFACE_KINDS: readonly IslandSurfaceKind[];
export declare const ISLAND_SURFACE_ACTION_ICONS: readonly IslandSurfaceActionIcon[];
export declare const ISLAND_SURFACE_MAX_TEXT: 64;
export declare const ISLAND_SURFACE_MAX_TITLE: 80;
export declare const ISLAND_SURFACE_MAX_SUBTITLE: 120;
export declare const ISLAND_SURFACE_MAX_BADGE: 24;
export declare const ISLAND_SURFACE_MAX_LABEL: 24;
export declare const ISLAND_SURFACE_MAX_HOLD_MS: 10000;
export declare const ISLAND_SURFACE_REVEAL_COOLDOWN_MS: 30000;
export declare const ISLAND_SURFACE_DEBOUNCE_MS: 250;
export declare const ISLAND_SURFACE_LINE_PRIORITY: Readonly<Record<IslandSurfaceLevel, number>>;
export declare const ISLAND_SURFACE_GLOW_PRIORITY: Readonly<{ steady: number; pulse: number }>;

export interface IslandSurfaceLineInput {
  /** Collapsed-bar text (trimmed and clamped to 64 characters). */
  text: string;
  /** Optional preset icon token (1-32 letters, digits or `-`). */
  icon?: string;
  /** Optional command id declared under `fuyu.commands` in `package.json`, executed when clicked. */
  command?: string;
  /** Priority tier; defaults to `"active"`. */
  level?: IslandSurfaceLevel;
  /** Optional time-to-live in milliseconds (`1000..3600000`). */
  ttlMs?: number;
}

export interface IslandSurfaceLineState {
  text: string;
  icon?: string;
  command?: string;
  level: IslandSurfaceLevel;
  priority: number;
  updatedAt: number;
  expiresAt: number | null;
}

export interface IslandSurfaceGlowInput {
  /** Preset semantic color token for the notch glow. */
  tone: IslandSurfaceGlowTone;
  /** Whether the glow pulses instead of breathing steadily. */
  pulse?: boolean;
  /** Optional time-to-live in milliseconds (`500..300000`). */
  ttlMs?: number;
}

export interface IslandSurfaceGlowState {
  tone: IslandSurfaceGlowTone;
  pulse: boolean;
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
}

export interface IslandSurfaceProgressState {
  value?: number;
  startedAt?: number;
  durationMs?: number;
  label?: string;
  updatedAt: number;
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
  /** Optional collapsed-item ids that bind this card as contextual hover preview. */
  chips?: string | readonly string[];
  /** Marks the card as urgent within the plugin priority tier. */
  urgent?: boolean;
  /** Primary action button. */
  action?: IslandSurfaceHoverAction;
  /** Secondary action button. */
  secondaryAction?: IslandSurfaceHoverAction;
}

export interface IslandSurfaceHoverCardState {
  title: string;
  subtitle: string;
  badge?: string;
  chips?: string;
  urgent: boolean;
  action?: IslandSurfaceHoverAction;
  secondaryAction?: IslandSurfaceHoverAction;
  updatedAt: number;
}

export interface IslandSurfaceRevealInput {
  /** Optional short reason string for diagnostics (clamped to 64 characters). */
  reason?: string;
  /** Optional duration in milliseconds to hold the island un-tucked (clamped to `0..10000`, default `4000`). */
  holdMs?: number;
}

export interface IslandSurfaceRevealState {
  reason?: string;
  holdMs: number;
  holdUntil: number;
  requestedAt: number;
  expiresAt: number;
}

export interface IslandSurfaceRevealResult {
  accepted: boolean;
  reason?: "disabled" | "rate-limited";
  retryAfterMs?: number;
  holdMs?: number;
  expiresAt?: number;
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
}

export interface IslandSurfaceSnapshot {
  plugins: IslandSurfacePluginState[];
  at: number;
}

export interface IslandSurfacePluginPolicy {
  surface?: boolean;
  glow?: boolean;
  reveal?: boolean;
}

export interface IslandSurfacePolicyInput {
  allowReveal?: boolean;
  defaultReveal?: boolean;
  plugins?: Readonly<Record<string, IslandSurfacePluginPolicy>>;
}

export type IslandSurfaceMethods = {
  /** Sets the calling plugin's collapsed-bar main line contribution. */
  setLine(params: IslandSurfaceLineInput): { accepted: true; priority: number; text: string; expiresAt: number | null };
  /** Sets the calling plugin's notch rim / ring glow contribution using a preset semantic tone. */
  setGlow(params: IslandSurfaceGlowInput): { accepted: true; priority: number; tone: IslandSurfaceGlowTone; pulse: boolean; expiresAt: number | null };
  /** Sets the calling plugin's progress ring contribution. */
  setProgress(params: IslandSurfaceProgressInput): { accepted: true };
  /** Sets the calling plugin's hover preview card contribution. */
  setHoverCard(params: IslandSurfaceHoverCardInput): { accepted: true };
  /** Requests a rate-limited, user-controlled reveal / brief hold of a tucked island. */
  requestReveal(params?: IslandSurfaceRevealInput): IslandSurfaceRevealResult;
  /** Clears all or specific surface contributions belonging to the calling plugin. */
  clear(params?: IslandSurfaceClearInput): { cleared: true };
  /** Returns the current active surface contributions across plugins. */
  snapshot(): IslandSurfaceSnapshot;
  /** Only Fuyu's own app windows may sync user surface preferences; plugins receive `forbidden`. */
  setPolicy(params: IslandSurfacePolicyInput): { ok: true };
};

export type IslandSurfaceEvents = {
  /** Fired (debounced per plugin) whenever active surface contributions change. */
  changed: IslandSurfaceSnapshot;
};

/** @since 0.3.18-beta.1 */
export declare const islandSurfaceV1: ServiceDefinition<IslandSurfaceMethods, IslandSurfaceEvents, Record<never, never>>;
