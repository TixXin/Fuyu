import { defineService } from "../define.mjs";

export const ISLAND_SURFACE_LEVELS = Object.freeze(["ambient", "active", "urgent"]);
export const ISLAND_SURFACE_GLOW_TONES = Object.freeze(["accent", "success", "warning", "danger", "info"]);
export const ISLAND_SURFACE_KINDS = Object.freeze(["line", "glow", "progress", "hoverCard", "reveal"]);
export const ISLAND_SURFACE_ACTION_ICONS = Object.freeze(["play", "pause", "next", "open"]);
export const ISLAND_SURFACE_MAX_TEXT = 64;
export const ISLAND_SURFACE_MAX_TITLE = 80;
export const ISLAND_SURFACE_MAX_SUBTITLE = 120;
export const ISLAND_SURFACE_MAX_BADGE = 24;
export const ISLAND_SURFACE_MAX_LABEL = 24;
export const ISLAND_SURFACE_MAX_HOLD_MS = 10_000;
export const ISLAND_SURFACE_REVEAL_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_DEBOUNCE_MS = 250;
export const ISLAND_SURFACE_LINE_PRIORITY = Object.freeze({ ambient: 25, active: 32, urgent: 48 });
export const ISLAND_SURFACE_GLOW_PRIORITY = Object.freeze({ steady: 35, pulse: 42 });

export const islandSurfaceV1 = defineService("island.surface/v1", {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    requestReveal: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
  },
  events: {
    changed: true,
  },
});
