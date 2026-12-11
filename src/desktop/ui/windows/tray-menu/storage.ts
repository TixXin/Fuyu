import { readString, writeString } from "../../lib/storage.ts";
import { parseTrayPluginCards } from "./pluginCards.ts";

export const TRAY_MENU_LAYOUT_KEY = "fuyu-tray-menu-layout";

export const TRAY_MENU_LAYOUTS = ["entry", "status", "compact"] as const;

export type TrayMenuLayout = (typeof TRAY_MENU_LAYOUTS)[number];

export function normalizeTrayMenuLayout(value: unknown): TrayMenuLayout {
  return TRAY_MENU_LAYOUTS.find((layout) => layout === value) ?? "entry";
}

export function loadTrayMenuLayout(): TrayMenuLayout {
  return normalizeTrayMenuLayout(readString(TRAY_MENU_LAYOUT_KEY));
}

export function saveTrayMenuLayout(layout: TrayMenuLayout) {
  return writeString(TRAY_MENU_LAYOUT_KEY, layout);
}

export const TRAY_PLUGIN_CARDS_KEY = "fuyu-tray-plugin-cards";

export function loadTrayPluginCards() {
  return parseTrayPluginCards(readString(TRAY_PLUGIN_CARDS_KEY));
}

export function saveTrayPluginCards(ids: readonly string[]) {
  return writeString(TRAY_PLUGIN_CARDS_KEY, JSON.stringify([...new Set(ids)]));
}
