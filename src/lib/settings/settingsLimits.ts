import type { CollapsedEdgeResize, HoverHapticStrength, PowerMode } from "./types";

export const AGENT_ALERT_SECONDS = [3, 5, 8, 15, 30] as const;
export const MESSAGE_PANEL_SECONDS = AGENT_ALERT_SECONDS;
export const MESSAGE_NOTICES = ["line", "banner", "panel"] as const;
export const TUCK_STYLES = ["edge", "line", "hidden"] as const;
export const TUCK_HINT_STYLES = ["none", "dot", "glow"] as const;
export const TUCK_HINT_COLORS = ["contrast", "island", "custom"] as const;
export const JELLYFISH_STYLES = ["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"] as const;
export const ISLAND_FONTS = ["system", "pixel", "rounded", "serif", "mono", "custom"] as const;
export const DEFAULT_FONT_SCALE = 100;
export const MIN_FONT_SCALE = 85;
export const MAX_FONT_SCALE = 125;
export const CUSTOM_FONT_ID_PATTERN = /^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/;

export const MAX_CUSTOM_SETTING_PRESETS = 6;
export const MIN_TOP_FILLET_RADIUS = 0;
export const MAX_TOP_FILLET_RADIUS = 12;
export const DEFAULT_ISLAND_CORNER_RADIUS = 24;
export const MIN_ISLAND_CORNER_RADIUS = 16;
export const MAX_ISLAND_CORNER_RADIUS = 40;
export const DEFAULT_ISLAND_MOTION_SPEED = 1;
export const MIN_ISLAND_MOTION_SPEED = 0.5;
export const MAX_ISLAND_MOTION_SPEED = 2;
export const DEFAULT_ISLAND_OPACITY = 100;
export const MIN_ISLAND_OPACITY = 20;
export const MAX_ISLAND_OPACITY = 100;
export const DEFAULT_IDLE_DIM_SECONDS = 30;
export const DEFAULT_IDLE_DIM_OPACITY = 35;
export const MIN_IDLE_DIM_OPACITY = 5;
export const MAX_IDLE_DIM_OPACITY = 90;
export const DEFAULT_HOVER_EXPAND_DELAY_MS = 0;
export const MIN_HOVER_EXPAND_DELAY_MS = 0;
export const MAX_HOVER_EXPAND_DELAY_MS = 1_000;
export const DEFAULT_HOVER_COLLAPSE_DELAY_MS = 0;
export const MIN_HOVER_COLLAPSE_DELAY_MS = 0;
export const MAX_HOVER_COLLAPSE_DELAY_MS = 2_000;
export const DEFAULT_HOVER_SWITCH_DELAY_MS = 0;
export const MIN_HOVER_SWITCH_DELAY_MS = 0;
export const MAX_HOVER_SWITCH_DELAY_MS = 1_000;
export const DEFAULT_AUTO_TUCK_RETRACT_DELAY_MS = 500;
export const MIN_AUTO_TUCK_RETRACT_DELAY_MS = 0;
export const MAX_AUTO_TUCK_RETRACT_DELAY_MS = 3_000;
export const DEFAULT_MAX_PANEL_HEIGHT = 320;
export const DEFAULT_SIDE_HEIGHT = 320;
export const MIN_SIDE_HEIGHT = 120;
export const MAX_SIDE_HEIGHT = 640;
export const MIN_MAX_PANEL_HEIGHT = 320;
export const MAX_MAX_PANEL_HEIGHT = 4320;
export const DEFAULT_PANEL_WIDTH = 800;
export const MIN_PANEL_WIDTH = 480;
export const MAX_PANEL_WIDTH = 7680;
export const MIN_COLLAPSED_WIDTH_EXTRA = -60;
export const MAX_COLLAPSED_WIDTH_EXTRA = MAX_PANEL_WIDTH - 340;
export const MIN_NOTCH_WING_MAX = 100;
export const MAX_NOTCH_WING_MAX = 170;
export const DEFAULT_SHELF_ITEMS = 100;
export const MIN_SHELF_ITEMS = 20;
export const MAX_SHELF_ITEMS = 200;
export const SHELF_CLEANUP_DAYS = [0, 1, 7, 30] as const;
export const DEFAULT_TASK_TEXT_COLOR = "#ffffff";

export function oneOf<T>(allowed: readonly T[], value: unknown, fallback: T): T {
  return (allowed as readonly unknown[]).includes(value) ? (value as T) : fallback;
}

export const COLLAPSED_EDGE_RESIZES = ["alt", "hold", "hover", "off"] as const satisfies readonly CollapsedEdgeResize[];
export const POWER_MODES = ["normal", "smart", "saver"] as const satisfies readonly PowerMode[];
export const HOVER_HAPTIC_STRENGTHS = ["light", "medium", "strong"] as const satisfies readonly HoverHapticStrength[];
