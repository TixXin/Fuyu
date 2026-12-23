import { invoke } from "@tauri-apps/api/core";

export type ThemeMarketAnswer = { themes: unknown[]; offline: boolean };

export function getThemeMarket() {
  return invoke<ThemeMarketAnswer>("get_theme_market");
}
