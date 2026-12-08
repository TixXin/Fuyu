export const SETTINGS_DARK_FILL = "#131417";
export const SETTINGS_LIGHT_FILL = "#eceef2";

export type SettingsToneWindow = {
  setBackgroundColor(color: string): Promise<void>;
  setTheme(theme: "light" | "dark"): Promise<void>;
};

export function syncSettingsWindowTone(
  appWindow: SettingsToneWindow,
  options: { light: boolean; isMacOS: boolean; onError?: (error: unknown) => void },
) {
  const failed = options.onError ?? ((error: unknown) => console.error("Failed to set the settings window's tone", error));
  if (options.isMacOS) {
    void appWindow.setTheme(options.light ? "light" : "dark").catch(failed);
    return;
  }
  void appWindow.setBackgroundColor(options.light ? SETTINGS_LIGHT_FILL : SETTINGS_DARK_FILL).catch(failed);
}
