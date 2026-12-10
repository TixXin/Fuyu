import type { SettingsText } from "../../../i18n/sections/settings/index.ts";
import type { IslandSettings } from "../../../lib/settings/types.ts";
import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";

type Text = (text: SettingsText) => string;
export type QuickOption = { value: string; label: Text };

type Base = { key: keyof IslandSettings; page: SettingsCategory; title: Text; hint?: Text };
export type QuickToggle = Base & { kind: "toggle" };
export type QuickChoice = Base & { kind: "choice"; options: readonly QuickOption[] };
export type QuickItem = QuickToggle | QuickChoice;

const toggle = (key: keyof IslandSettings, page: SettingsCategory, title: Text, hint?: Text): QuickToggle => ({ kind: "toggle", key, page, title, hint });

export const QUICK_ITEMS: readonly QuickItem[] = [
  toggle("rotateTodos", "todos", (s) => s.todo.rotateTodos),
  toggle("carryOverIncompleteTodos", "todosArchive", (s) => s.todo.carryOverIncomplete),
  toggle("lyricsOnIsland", "music", (s) => s.lyrics.onIsland),
  toggle("lyricsOnline", "musicLyrics", (s) => s.lyrics.online),
  toggle("screenshotGuides", "screenshot", (s) => s.screenshot.guides),
  {
    kind: "choice", key: "translationTarget", page: "translation", title: (s) => s.translation.target,
    options: [{ value: "window", label: (s) => s.translation.targetWindow }, { value: "island", label: (s) => s.translation.targetIsland }],
  },
  toggle("shelfExpandOnDrop", "shelf", (s) => s.fileShelf.expandOnDrop),
  toggle("shelfRemoveMissing", "shelf", (s) => s.fileShelf.removeMissing),
];

export function quickItemsOn(pages: readonly SettingsCategory[]): QuickItem[] {
  return QUICK_ITEMS.filter((item) => pages.includes(item.page));
}

export function quickValue(item: QuickItem, settings: IslandSettings): string | boolean {
  return item.kind === "toggle" ? Boolean(settings[item.key]) : String(settings[item.key]);
}

export function quickPatch(item: QuickItem, value: string | boolean): Partial<IslandSettings> {
  return { [item.key]: value } as Partial<IslandSettings>;
}
