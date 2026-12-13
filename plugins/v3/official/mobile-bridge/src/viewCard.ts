import type { MobileCard, MobileListCard, MobileSurfaceLevel } from "@fuyu/plugin-services";
import {
  VIEW_PROTOCOL_VERSION,
  actionSafetyLevel,
  adaptViewForSurface,
  fromCommandView,
  resolveViewText,
  toMobileCard,
  type LegacyCommandView,
  type ViewAction as UnifiedViewAction,
  type ViewAdaptWarning,
  type ViewDocument,
} from "@fuyu/plugin-view";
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
  dispatchKind?: "callback" | "command" | "openUrl";
  command?: string;
  args?: unknown;
}

export interface ViewItemTarget {
  section: string | null;
  action: ViewAction | null;
}

export interface ViewCard {
  card: MobileCard;
  view: ViewDocument;
  items: Map<string, ViewItemTarget>;
  warnings: readonly ViewAdaptWarning[];
}

const ICON = /^[a-z][a-z0-9-]{0,31}$/;

const isObject = (value: unknown): value is Json => typeof value === "object" && value !== null && !Array.isArray(value);

export function isViewDocument(value: unknown): value is ViewDocument {
  return isObject(value) && value.protocol === VIEW_PROTOCOL_VERSION && isObject(value.block);
}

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

function unifiedActionToTarget(action: UnifiedViewAction | undefined, locale: Locale): ViewAction | null {
  if (!action) return null;
  if (action.dispatch.kind === "copy" || action.dispatch.kind === "openUrl" || action.dispatch.kind === "intent") return null;
  const title = resolveViewText(action.title, locale, action.id).trim().slice(0, 24);
  const destructive = actionSafetyLevel(action) === "control";
  if (action.dispatch.kind === "command") {
    return {
      id: action.id,
      title: title || action.id.slice(0, 24),
      destructive,
      dispatchKind: "command",
      command: action.dispatch.command,
      args: action.dispatch.args,
    };
  }
  return {
    id: action.dispatch.action || action.id,
    title: title || action.id.slice(0, 24),
    destructive,
    dispatchKind: "callback",
  };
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

function buildLegacyListCard(view: Json, locale: Locale, staleAfterMs?: number): ViewCard {
  const items = new Map<string, ViewItemTarget>();
  const rows: MobileListCard["items"] = [];
  const sections = Array.isArray(view.sections) ? view.sections : [];
  for (const section of sections) {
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
      rows.push({
        id: raw.id,
        title,
        ...(text ? { caption: text } : {}),
        ...(icon ? { icon } : {}),
        ...(action ? { action: { method: methodFor(action) as string, label: action.title } } : {}),
      });
      items.set(raw.id, { section: sectionId, action });
    }
  }
  const title = viewText(view.navigationTitle, locale).trim().slice(0, 80);
  const card: MobileListCard = { kind: "list", ...(title ? { title } : {}), items: rows, ...(staleAfterMs ? { staleAfterMs } : {}) };
  const unified = fromCommandView(view as LegacyCommandView);
  const adapted = adaptViewForSurface(staleAfterMs ? { ...unified, staleAfterMs } : unified, "mobile", { locale });
  return { card, view: adapted.view, items, warnings: adapted.warnings };
}

function rewriteActionsForMobileBridge(doc: ViewDocument, locale: Locale): { view: ViewDocument; items: Map<string, ViewItemTarget> } {
  const items = new Map<string, ViewItemTarget>();
  const block = doc.block;
  if (block.type === "list") {
    const rawItems = block.items ?? block.sections?.flatMap((sec) => sec.items) ?? [];
    const nextItems = rawItems.map((entry) => {
      const target = unifiedActionToTarget(entry.actions?.[0], locale);
      items.set(entry.id, { section: null, action: target });
      const method = methodFor(target);
      const firstAction = entry.actions?.[0];
      if (!firstAction) return entry;
      if (firstAction.dispatch.kind === "openUrl") return entry;
      if (!method) return { ...entry, actions: undefined };
      return {
        ...entry,
        actions: [{ ...firstAction, dispatch: { kind: "callback" as const, action: method } }],
      };
    });
    return { view: { ...doc, block: { ...block, items: nextItems, sections: undefined } }, items };
  }
  if (block.type === "controls") {
    const nextControls = block.items.map((ctrl) => {
      const target = unifiedActionToTarget(ctrl.action, locale);
      items.set(ctrl.id, { section: null, action: target });
      const method = methodFor(target);
      if (ctrl.action.dispatch.kind === "openUrl") return ctrl;
      return {
        ...ctrl,
        action: method ? { ...ctrl.action, dispatch: { kind: "callback" as const, action: method } } : ctrl.action,
      };
    });
    return { view: { ...doc, block: { ...block, items: nextControls } }, items };
  }
  if (block.type === "metric") {
    const primary = block.actions?.[0];
    const target = unifiedActionToTarget(primary, locale);
    if (target) {
      items.set(target.id, { section: null, action: target });
      const method = methodFor(target);
      if (primary && method) {
        return {
          view: { ...doc, block: { ...block, actions: [{ ...primary, dispatch: { kind: "callback" as const, action: method } }] } },
          items,
        };
      }
    }
  }
  return { view: doc, items };
}

export function viewCard(view: unknown, locale: Locale, staleAfterMs?: number): ViewCard | null {
  if (!isObject(view)) return null;
  if (!isViewDocument(view)) {
    if (view.type === "list" && Array.isArray(view.sections)) {
      return buildLegacyListCard(view, locale, staleAfterMs);
    }
    if (view.type === "grid" || view.type === "detail" || view.type === "form") {
      const converted = fromCommandView(view as LegacyCommandView);
      return viewCard(converted, locale, staleAfterMs);
    }
    return null;
  }
  const withStale = staleAfterMs && view.staleAfterMs === undefined ? { ...view, staleAfterMs } : view;
  const adapted = adaptViewForSurface(withStale, "mobile", { locale });
  const rewritten = rewriteActionsForMobileBridge(adapted.view, locale);
  const compat = toMobileCard(rewritten.view, locale);
  return {
    card: compat.card as unknown as MobileCard,
    view: rewritten.view,
    items: rewritten.items,
    warnings: [...adapted.warnings, ...compat.warnings],
  };
}
