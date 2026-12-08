const FONT_UI = '"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif';

export const PLUGIN_THEME_TOKENS = Object.freeze({
  "--fuyu-plugin-text": Object.freeze({ dark: "rgba(248, 246, 240, 0.96)", light: "rgba(24, 24, 30, 0.94)" }),
  "--fuyu-plugin-text-secondary": Object.freeze({ dark: "rgba(248, 246, 240, 0.68)", light: "rgba(24, 24, 30, 0.7)" }),
  "--fuyu-plugin-text-muted": Object.freeze({ dark: "rgba(248, 246, 240, 0.54)", light: "rgba(24, 24, 30, 0.56)" }),
  "--fuyu-plugin-surface": Object.freeze({ dark: "rgba(255, 255, 255, 0.06)", light: "rgba(0, 0, 0, 0.05)" }),
  "--fuyu-plugin-surface-hover": Object.freeze({ dark: "rgba(255, 255, 255, 0.1)", light: "rgba(0, 0, 0, 0.08)" }),
  "--fuyu-plugin-border": Object.freeze({ dark: "rgba(255, 255, 255, 0.12)", light: "rgba(0, 0, 0, 0.09)" }),
  "--fuyu-plugin-accent": Object.freeze({ dark: "#74d6ff", light: "#0a7fd1" }),
  "--fuyu-plugin-on-accent": Object.freeze({ dark: "#06202c", light: "#ffffff" }),
  "--fuyu-plugin-success": Object.freeze({ dark: "#34c759", light: "#1f8a5b" }),
  "--fuyu-plugin-info": Object.freeze({ dark: "#74d6ff", light: "#0a6db3" }),
  "--fuyu-plugin-warning": Object.freeze({ dark: "#ffd166", light: "#9a6700" }),
  "--fuyu-plugin-danger": Object.freeze({ dark: "#ff7a7a", light: "#c42b2b" }),
  "--fuyu-plugin-font": Object.freeze({ dark: FONT_UI, light: FONT_UI }),
  "--fuyu-plugin-radius": Object.freeze({ dark: "8px", light: "8px" }),
});

export const SLOT_THEME = Object.freeze(Object.keys(PLUGIN_THEME_TOKENS));

export const SLOT_THEME_SET = new Set(SLOT_THEME);

export function pluginTokensCss(selector = ".plugin-slot") {
  const darkLines = SLOT_THEME.map((name) => `  ${name}: ${PLUGIN_THEME_TOKENS[name].dark};`);
  const lightLines = SLOT_THEME
    .filter((name) => PLUGIN_THEME_TOKENS[name].light !== PLUGIN_THEME_TOKENS[name].dark)
    .map((name) => `  ${name}: ${PLUGIN_THEME_TOKENS[name].light};`);
  return [
    `${selector} {`,
    "  color-scheme: dark;",
    ...darkLines,
    "}",
    "",
    `:is(.island-light, [data-theme="light"]) ${selector} {`,
    "  color-scheme: light;",
    ...lightLines,
    "}",
    "",
  ].join("\n");
}
