export interface PluginThemeTokenSpec {
  readonly dark: string;
  readonly light: string;
}

export type PluginThemeTokenName =
  | "--fuyu-plugin-text"
  | "--fuyu-plugin-text-secondary"
  | "--fuyu-plugin-text-muted"
  | "--fuyu-plugin-surface"
  | "--fuyu-plugin-surface-hover"
  | "--fuyu-plugin-border"
  | "--fuyu-plugin-accent"
  | "--fuyu-plugin-on-accent"
  | "--fuyu-plugin-success"
  | "--fuyu-plugin-info"
  | "--fuyu-plugin-warning"
  | "--fuyu-plugin-danger"
  | "--fuyu-plugin-font"
  | "--fuyu-plugin-radius"
  | "--fuyu-plugin-accent-soft"
  | "--fuyu-plugin-success-soft"
  | "--fuyu-plugin-warning-soft"
  | "--fuyu-plugin-danger-soft"
  | "--fuyu-plugin-focus-ring"
  | "--fuyu-plugin-glass"
  | "--fuyu-plugin-glass-blur"
  | "--fuyu-plugin-shadow"
  | "--fuyu-plugin-radius-sm"
  | "--fuyu-plugin-radius-lg"
  | "--fuyu-plugin-radius-xl"
  | "--fuyu-plugin-radius-pill"
  | "--fuyu-plugin-space-xs"
  | "--fuyu-plugin-space-sm"
  | "--fuyu-plugin-space-md"
  | "--fuyu-plugin-space-lg"
  | "--fuyu-plugin-space-xl"
  | "--fuyu-plugin-motion-fast"
  | "--fuyu-plugin-motion-base"
  | "--fuyu-plugin-motion-medium"
  | "--fuyu-plugin-ease"
  | "--fuyu-plugin-ease-out";

/** Default dark and light values for every public `--fuyu-plugin-*` design token. */
export declare const PLUGIN_THEME_TOKENS: Readonly<Record<PluginThemeTokenName, PluginThemeTokenSpec>>;

/** Ordered list of every public `--fuyu-plugin-*` design token defined on plugin slots. */
export declare const SLOT_THEME: readonly PluginThemeTokenName[];

export declare const SLOT_THEME_SET: ReadonlySet<string>;

/** Renders the canonical dark/light CSS token block for a slot selector. */
export function pluginTokensCss(selector?: string): string;

/** Renders the canonical ViewPill CSS rules using `--fuyu-plugin-*` tokens, container-query narrow collapse and reduced-motion support. */
export function pluginViewPillCss(selector?: string): string;
