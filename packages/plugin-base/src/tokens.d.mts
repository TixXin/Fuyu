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
  | "--fuyu-plugin-radius";

/** Default dark and light values for every public `--fuyu-plugin-*` design token. */
export declare const PLUGIN_THEME_TOKENS: Readonly<Record<PluginThemeTokenName, PluginThemeTokenSpec>>;

/** Ordered list of every public `--fuyu-plugin-*` design token defined on plugin slots. */
export declare const SLOT_THEME: readonly PluginThemeTokenName[];

export declare const SLOT_THEME_SET: ReadonlySet<string>;

/** Renders the canonical dark/light CSS token block for a slot selector. */
export function pluginTokensCss(selector?: string): string;

/** Renders the canonical ViewPill CSS rules using `--fuyu-plugin-*` tokens, container-query narrow collapse and reduced-motion support. */
export function pluginViewPillCss(selector?: string): string;
