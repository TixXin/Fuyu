import { defineService } from "../define.mjs";

export const JELLYFISH_STYLES = Object.freeze(["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"]);
export const THEME_MODES = Object.freeze(["dark", "light", "system"]);
export const RESOLVED_THEMES = Object.freeze(["dark", "light"]);
export const APPEARANCE_MODES = Object.freeze(["classic", "liquidGlass"]);
export const ISLAND_FORMS = Object.freeze(["auto", "top", "pill", "notch"]);
export const MASCOT_MOODS = Object.freeze([
  "idle",
  "running",
  "waiting",
  "failed",
  "done",
  "sleep",
  "stale",
  "compacting",
  "playing",
  "focus",
]);

export const appearanceV1 = defineService("appearance/v1", {
  methods: {
    get: true,
    current: true,
    themes: true,
    report: true,
    setMood: true,
    clearMood: true,
    moods: true,
  },
  events: {
    changed: true,
    moodChanged: true,
  },
});
