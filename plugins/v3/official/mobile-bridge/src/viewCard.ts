import type { MobileListCard, MobileSurfaceLevel } from "@fuyu/plugin-services";
import type { Locale } from "./locale.ts";

export const VIEW_REFRESH = "refresh";
export const VIEW_RUN = "run";
export const VIEW_RUN_DANGER = "runDanger";
export const MAX_CARD_ITEMS = 50;
export const MIN_STALE_MS = 10_000;
export const MAX_STALE_MS = 86_400_000;

type Json = Record<string, unknown>;

export interface ViewAction {
  id: string;
  title: string;
  destructive: boolean;
}

export interface ViewItemTarget {
  section: string | null;
  action: ViewAction | null;
}

export interface ViewCard {
  card: MobileListCard;
  items: Map<string, ViewItemTarget>;
}

const ICON = /^[a-z][a-z0-9-]{0,31}$/;

const isObject = (value: unknown): value is Json => typeof value === "object" && value !== null && !Array.isArray(value);

export function viewText(value: unknown, locale: Locale): string {
  if (typeof value === "string") return value;
  if (!isObject(value)) return "";
  const first = locale === "en" ? value.en : value["zh-CN"];
  const second = locale === "en" ? value["zh-CN"] : value.en;
  return typeof first === "string" && first ? first : typeof second === "string" ? second : "";
}

export function viewMethods(level: MobileSurfaceLevel): { name: string; level: MobileSurfaceLevel }[] {
  const methods: { name: string; level: MobileSurfaceLevel }[] = [{ name: VIEW_REFRESH, level: "read" }];
  if (level !== "read") methods.push({ name: VIEW_RUN, level: "write" });
  if (level === "control") methods.push({ name: VIEW_RUN_DANGER, level: "control" });
  return methods;
}

export function methodFor(action: ViewAction | null): string | null {
  if (!action) return null;
  return action.destructive ? VIEW_RUN_DANGER : VIEW_RUN;
}

export function mainAction(actions: unknown, locale: Locale): ViewAction | null {
  if (!Array.isArray(actions)) return null;
  const usable = actions.filter((action): action is Json => isObject(action) && typeof action.id === "string" && action.id !== "" && action.copy === undefined && action.openUrl === undefined);
  const picked = usable.find((action) => action.primary === true) ?? usable[0];
  if (!picked) return null;
  const title = viewText(picked.title, locale).trim().slice(0, 24);
  return { id: picked.id as string, title: title || (picked.id as string).slice(0, 24), destructive: picked.style === "destructive" };
}

function caption(item: Json, locale: Locale): string | undefined {
  const parts = [viewText(item.subtitle, locale)];
  if (Array.isArray(item.accessories)) {
    for (const accessory of item.accessories.slice(0, 3)) if (isObject(accessory)) parts.push(viewText(accessory.text, locale));
  }
  const joined = parts.map((part) => part.trim()).filter(Boolean).join(" · ");
  return joined ? joined.slice(0, 160) : undefined;
}

function iconName(value: unknown): string | undefined {
  return typeof value === "string" && ICON.test(value) ? value : undefined;
}

export function staleAfterOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? Math.min(MAX_STALE_MS, Math.max(MIN_STALE_MS, Math.round(value))) : undefined;
}

export function viewCard(view: unknown, locale: Locale, staleAfterMs?: number): ViewCard | null {
  if (!isObject(view) || view.type !== "list" || !Array.isArray(view.sections)) return null;
  const items = new Map<string, ViewItemTarget>();
  const rows: MobileListCard["items"] = [];
  for (const section of view.sections) {
    if (!isObject(section) || !Array.isArray(section.items)) continue;
    const sectionId = typeof section.id === "string" ? section.id : null;
    for (const raw of section.items) {
      if (rows.length >= MAX_CARD_ITEMS) break;
      if (!isObject(raw) || typeof raw.id !== "string" || raw.id === "" || raw.id.length > 64 || items.has(raw.id)) continue;
      const title = viewText(raw.title, locale).trim().slice(0, 120);
      if (!title) continue;
      const action = mainAction(raw.actions, locale);
      const text = caption(raw, locale);
      const icon = iconName(raw.icon);
      rows.push({ id: raw.id, title, ...(text ? { caption: text } : {}), ...(icon ? { icon } : {}), ...(action ? { action: { method: methodFor(action) as string, label: action.title } } : {}) });
      items.set(raw.id, { section: sectionId, action });
    }
  }
  const title = viewText(view.navigationTitle, locale).trim().slice(0, 80);
  return { card: { kind: "list", ...(title ? { title } : {}), items: rows, ...(staleAfterMs ? { staleAfterMs } : {}) }, items };
}
