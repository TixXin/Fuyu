import type { SettingsCategory } from "./categories.ts";

export type SettingsPageWidth = "standard" | "wide";

export const WIDE_SETTINGS_PAGES: ReadonlySet<SettingsCategory> = new Set<SettingsCategory>([
  "overview",
  "islandLayout",
  "islandPanel",
  "sideDocks",
  "shortcutsReference",
  "agents",
  "pluginsV3",
  "pluginSettings",
  "pluginDiagnostics",
  "pluginMarket",
  "actions",
]);

export function pageWidthOf(category: SettingsCategory): SettingsPageWidth {
  return WIDE_SETTINGS_PAGES.has(category) ? "wide" : "standard";
}
