export type SystemLevelsConfig = {
  hideNativeOsd: boolean;
};

export const DEFAULT_SYSTEM_LEVELS_CONFIG: SystemLevelsConfig = {
  hideNativeOsd: false,
};

export function readSystemLevelsConfig(raw: Readonly<Record<string, unknown>>): SystemLevelsConfig {
  return {
    hideNativeOsd: raw.hideNativeOsd === true,
  };
}

export function shouldHideNativeOsd(
  config: SystemLevelsConfig,
  options: { isMacOS: boolean; quiet: boolean; pluginEnabled: boolean },
): boolean {
  return !options.isMacOS && options.pluginEnabled && !options.quiet && config.hideNativeOsd;
}
