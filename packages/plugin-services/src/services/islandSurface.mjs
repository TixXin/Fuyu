import { defineService } from "../define.mjs";

export const ISLAND_SURFACE_LEVELS = Object.freeze(["ambient", "active", "urgent", "elevated"]);
export const ISLAND_SURFACE_LANES = Object.freeze(["background", "active", "elevated", "privacy"]);
export const ISLAND_SURFACE_GLOW_TONES = Object.freeze(["accent", "success", "warning", "danger", "info"]);
export const ISLAND_SURFACE_KINDS = Object.freeze(["line", "glow", "progress", "hoverCard", "reveal", "hold", "banner", "wings", "pageRequest", "status", "trail", "sideRow", "badge", "tint"]);
export const ISLAND_SURFACE_BANNER_GROWS = Object.freeze(["compact", "medium", "large"]);
export const ISLAND_SURFACE_BANNER_ACTION_TONES = Object.freeze(["default", "primary", "danger"]);
export const ISLAND_SURFACE_STATUS_STATES = Object.freeze(["idle", "running", "waiting", "attention"]);
export const ISLAND_SURFACE_MAX_BANNER_ACTIONS = 2;
export const ISLAND_SURFACE_DEFAULT_BANNER_TTL_MS = 5_000;
export const ISLAND_SURFACE_MAX_BANNER_TTL_MS = 15_000;
export const ISLAND_SURFACE_DEFAULT_WINGS_TTL_MS = 1_500;
export const ISLAND_SURFACE_MAX_WINGS_TTL_MS = 2_000;
export const ISLAND_SURFACE_WINGS_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS = 10_000;
export const ISLAND_SURFACE_FORBIDDEN_INTERRUPT_ICONS = Object.freeze([
  "volume", "volume-2", "volume-x", "mute", "brightness", "lock", "unlock", "caps-lock",
  "battery", "battery-low", "bluetooth", "wifi", "mic", "microphone", "camera",
  "bell", "calendar", "music", "bot", "agent", "message", "mail",
]);
export const ISLAND_SURFACE_DEFAULT_PAGE_REQUEST_TTL_MS = 10_000;
export const ISLAND_SURFACE_MAX_PAGE_REQUEST_TTL_MS = 30_000;
export const ISLAND_SURFACE_DEFAULT_STATUS_TTL_MS = 60_000;
export const ISLAND_SURFACE_MAX_STATUS_TTL_MS = 300_000;
export const ISLAND_SURFACE_ACTION_ICONS = Object.freeze(["play", "pause", "next", "open"]);
export const ISLAND_SURFACE_HOVER_CATEGORIES = Object.freeze(["plugin"]);
export const ISLAND_SURFACE_BUILTIN_HOVER_CATEGORIES = Object.freeze(["agent", "music", "meeting", "todo", "unread", "timer", "calendar", "clock"]);
export const ISLAND_SURFACE_SEGMENT_KINDS = Object.freeze(["text", "icon", "progress", "countdown"]);
export const ISLAND_SURFACE_MAX_TEXT = 64;
export const ISLAND_SURFACE_MAX_TITLE = 80;
export const ISLAND_SURFACE_MAX_SUBTITLE = 120;
export const ISLAND_SURFACE_MAX_BADGE = 24;
export const ISLAND_SURFACE_MAX_LABEL = 24;
export const ISLAND_SURFACE_MAX_SEGMENTS = 6;
export const ISLAND_SURFACE_MAX_HOLD_MS = 10_000;
export const ISLAND_SURFACE_DEFAULT_LINE_TTL_MS = 60_000;
export const ISLAND_SURFACE_DEFAULT_ELEVATED_LINE_TTL_MS = 30_000;
export const ISLAND_SURFACE_DEFAULT_GLOW_TTL_MS = 15_000;
export const ISLAND_SURFACE_DEFAULT_PROGRESS_TTL_MS = 120_000;
export const ISLAND_SURFACE_DEFAULT_URGENT_HOVER_CARD_TTL_MS = 30_000;
export const ISLAND_SURFACE_DEFAULT_HOLD_TTL_MS = 60_000;
export const ISLAND_SURFACE_MAX_HOLD_TTL_MS = 300_000;
export const ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS = 300_000;
export const ISLAND_SURFACE_HOLD_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_REVEAL_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_TINT_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_DEBOUNCE_MS = 250;
export const ISLAND_SURFACE_ATTENTION_WINDOW_MS = 600_000;
export const ISLAND_SURFACE_ATTENTION_MAX = 3;
export const ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD = 3;
export const ISLAND_SURFACE_LINE_PRIORITY = Object.freeze({ ambient: 25, active: 32, urgent: 48, elevated: 60 });
export const ISLAND_SURFACE_GLOW_PRIORITY = Object.freeze({ steady: 35, pulse: 42, elevatedSteady: 58, elevatedPulse: 68 });
export const ISLAND_SURFACE_LANE_RANGE = Object.freeze({
  background: Object.freeze({ min: 1, max: 29 }),
  active: Object.freeze({ min: 30, max: 48 }),
  elevated: Object.freeze({ min: 50, max: 79 }),
});
export const ISLAND_SURFACE_GLOW_LANE_RANGE = Object.freeze({
  active: Object.freeze({ min: 35, max: 42 }),
  elevated: Object.freeze({ min: 50, max: 79 }),
  privacy: Object.freeze({ min: 80, max: 90 }),
});

export const islandSurfaceV1 = defineService("island.surface/v1", {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    setHold: true,
    requestReveal: true,
    setTrail: true,
    setSideRow: true,
    setBadge: true,
    setTint: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
    reportFeedback: true,
    restorePlugin: true,
    showBanner: true,
    flashWings: true,
    requestPage: true,
    setStatus: true,
  },
  events: {
    changed: true,
  },
});
