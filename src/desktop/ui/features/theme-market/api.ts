import { invoke } from "@tauri-apps/api/core";

export type ThemeMarketAnswer = { themes: unknown[]; offline: boolean; savedAt: number | null };

export function getThemeMarket() {
  return invoke<ThemeMarketAnswer>("get_theme_market");
}
