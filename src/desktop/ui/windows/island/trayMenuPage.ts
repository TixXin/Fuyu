import { pageSlot } from "./slots/pageSlot.ts";
import type { BuiltinPage, IslandPage } from "./types.ts";

const TRAY_MENU_ALIASES: Readonly<Record<string, BuiltinPage>> = {
  todo: "todo",
  notes: "todo",
  calendar: "calendar",
  "file-shelf": "shelf",
  agent: "agents",
};

export function trayMenuIslandPage(page: unknown): IslandPage | null {
  if (typeof page !== "string" || !page) return null;
  if (Object.prototype.hasOwnProperty.call(TRAY_MENU_ALIASES, page)) return TRAY_MENU_ALIASES[page];
  const registered = pageSlot.items().find((item) => item.id === page);
  return registered ? (registered.id as IslandPage) : null;
}
