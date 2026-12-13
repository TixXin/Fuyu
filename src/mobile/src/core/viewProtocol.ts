import type { Card, Control, Level, ListItem, Tone } from "./surfaces.ts";

export const VIEW_PROTOCOL_VERSION = "fuyu-view/v1";

export type ViewText = string | Record<string, string>;
export type ViewIcon = string | { name?: string; emoji?: string; url?: string };
export type ViewTrendDirection = "up" | "down" | "flat";

export type ViewActionDispatch =
  | { kind: "callback"; action: string; payload?: unknown }
  | { kind: "command"; command: string; args?: unknown }
  | { kind: "openUrl"; url: string };

export type ViewAction = {
  id: string;
  title: ViewText;
  tone?: Tone;
  primary?: boolean;
  destructive?: boolean;
  safetyLevel?: Level;
  dispatch: ViewActionDispatch;
};

export type ViewListItem = {
  id: string;
  title: ViewText;
  subtitle?: ViewText;
  icon?: ViewIcon;
  actions?: ViewAction[];
};

export type ViewControl =
  | { kind: "button"; id: string; label: ViewText; action: ViewAction }
  | { kind: "toggle"; id: string; label: ViewText; value: boolean; action: ViewAction }
  | { kind: "slider"; id: string; label: ViewText; value: number; min: number; max: number; step: number; action: ViewAction };

export type ViewBlock =
  | {
      type: "metric";
      value: ViewText;
      label: ViewText;
      caption?: ViewText;
      icon?: ViewIcon;
      tone?: Tone;
      trend?: { direction: ViewTrendDirection; label?: ViewText; tone?: Tone };
      progress?: number;
      staleAfterMs?: number;
      actions?: ViewAction[];
    }
  | {
      type: "list";
      items: ViewListItem[];
    }
  | {
      type: "controls";
      items: ViewControl[];
    };

export type ViewDocument = {
  protocol: typeof VIEW_PROTOCOL_VERSION;
  id?: string;
  title?: ViewText;
  staleAfterMs?: number;
  safetyLevel?: Level;
  block: ViewBlock;
};

const TONES: Tone[] = ["neutral", "accent", "success", "warning", "danger", "info"];
const LEVELS: Level[] = ["read", "write", "control"];

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const finite = (value: unknown): number | null => (typeof value === "number" && Number.isFinite(value) ? value : null);
const trimWords = (value: unknown, max: number): string | undefined => (typeof value === "string" && value.trim() ? value.trim().slice(0, max) : undefined);

export function normalizeViewTone(value: unknown): Tone {
  if (value === "default") return "neutral";
  return typeof value === "string" && TONES.includes(value as Tone) ? (value as Tone) : "neutral";
}

export function resolveViewText(value: unknown, lang: "zh" | "en", fallback = ""): string {
  if (typeof value === "string") return value.trim() || fallback;
  if (!isObject(value)) return fallback;
  const order = lang === "en" ? ["en", "zh-CN", "zh"] : ["zh-CN", "zh", "en"];
  for (const key of order) {
    const picked = value[key];
    if (typeof picked === "string" && picked.trim()) return picked.trim();
  }
  for (const entry of Object.values(value)) {
    if (typeof entry === "string" && entry.trim()) return entry.trim();
  }
  return fallback;
}

export function isSafeHttpUrl(url: unknown): url is string {
  if (typeof url !== "string") return false;
  const trimmed = url.trim();
  if (!trimmed || trimmed.length > 2048) return false;
  return /^https?:\/\/[^\s]+$/i.test(trimmed);
}

export function iconNameOf(icon: ViewIcon | undefined): string | undefined {
  if (typeof icon === "string") return /^[a-z][a-z0-9-]{0,31}$/.test(icon) ? icon : undefined;
  if (isObject(icon) && typeof icon.name === "string" && /^[a-z][a-z0-9-]{0,31}$/.test(icon.name)) return icon.name;
  return undefined;
}

function readTextValue(value: unknown, max: number): ViewText | undefined {
  if (typeof value === "string") return trimWords(value, max);
  if (!isObject(value)) return undefined;
  const out: Record<string, string> = {};
  for (const [key, item] of Object.entries(value)) {
    if (typeof item === "string" && item.trim()) out[key] = item.trim().slice(0, max);
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

function readIconValue(value: unknown): ViewIcon | undefined {
  if (typeof value === "string" && value.trim()) return value.trim().slice(0, 48);
  if (!isObject(value)) return undefined;
  if (typeof value.name === "string" && value.name.trim()) return { name: value.name.trim().slice(0, 32) };
  if (typeof value.emoji === "string" && value.emoji.trim()) return { emoji: value.emoji.trim().slice(0, 16) };
  return undefined;
}

function readAction(value: unknown): ViewAction | null {
  if (!isObject(value)) return null;
  const id = trimWords(value.id, 64);
  const title = readTextValue(value.title, 40) ?? id;
  if (!id || !title || !isObject(value.dispatch)) return null;
  const kind = value.dispatch.kind;
  let dispatch: ViewActionDispatch | null = null;
  if (kind === "callback") {
    const action = trimWords(value.dispatch.action, 64);
    if (action) dispatch = { kind: "callback", action, ...(value.dispatch.payload === undefined ? {} : { payload: value.dispatch.payload }) };
  } else if (kind === "command") {
    const command = trimWords(value.dispatch.command, 64);
    if (command) dispatch = { kind: "command", command, ...(value.dispatch.args === undefined ? {} : { args: value.dispatch.args }) };
  } else if (kind === "openUrl" && isSafeHttpUrl(value.dispatch.url)) {
    dispatch = { kind: "openUrl", url: value.dispatch.url.trim() };
  }
  if (!dispatch) return null;
  const safetyLevel = LEVELS.includes(value.safetyLevel as Level) ? (value.safetyLevel as Level) : undefined;
  return {
    id,
    title,
    ...(value.tone !== undefined ? { tone: normalizeViewTone(value.tone) } : {}),
    ...(value.primary === true ? { primary: true } : {}),
    ...(value.destructive === true ? { destructive: true } : {}),
    ...(safetyLevel ? { safetyLevel } : {}),
    dispatch,
  };
}

function readControl(value: unknown): ViewControl | null {
  if (!isObject(value)) return null;
  const id = trimWords(value.id, 64);
  const label = readTextValue(value.label, 48);
  const action = readAction(value.action);
  if (!id || !label || !action) return null;
  if (value.kind === "button") return { kind: "button", id, label, action };
  if (value.kind === "toggle") return { kind: "toggle", id, label, value: value.value === true, action };
  if (value.kind !== "slider") return null;
  const [current, min, max] = [finite(value.value), finite(value.min), finite(value.max)];
  if (current === null || min === null || max === null || min >= max) return null;
  const rawStep = finite(value.step);
  const step = rawStep !== null && rawStep > 0 ? rawStep : (max - min) / 10;
  return { kind: "slider", id, label, value: Math.min(max, Math.max(min, current)), min, max, step, action };
}

function readBlock(raw: unknown, title: ViewText | undefined): ViewBlock | null {
  if (!isObject(raw) || typeof raw.type !== "string") return null;
  if (raw.type === "stack" && Array.isArray(raw.children) && raw.children.length > 0) {
    return readBlock(raw.children[0], title);
  }
  if (raw.type === "metric") {
    const value = readTextValue(raw.value, 80);
    if (!value) return null;
    const label = readTextValue(raw.label, 80) ?? title ?? "";
    const caption = readTextValue(raw.caption, 160);
    const icon = readIconValue(raw.icon);
    const progress = finite(raw.progress);
    const staleAfterMs = finite(raw.staleAfterMs);
    const actions = Array.isArray(raw.actions) ? raw.actions.map(readAction).filter((item): item is ViewAction => item !== null).slice(0, 2) : undefined;
    const trendLabel = isObject(raw.trend) ? (readTextValue(raw.trend.label, 40) ?? readTextValue(raw.trend.text, 40)) : undefined;
    const trend =
      isObject(raw.trend) && (raw.trend.direction === "up" || raw.trend.direction === "down" || raw.trend.direction === "flat")
        ? {
            direction: raw.trend.direction as ViewTrendDirection,
            ...(trendLabel ? { label: trendLabel } : {}),
            ...(raw.trend.tone !== undefined ? { tone: normalizeViewTone(raw.trend.tone) } : {}),
          }
        : undefined;
    return {
      type: "metric",
      value,
      label,
      ...(caption ? { caption } : {}),
      ...(icon ? { icon } : {}),
      tone: normalizeViewTone(raw.tone),
      ...(trend ? { trend } : {}),
      ...(progress !== null && progress >= 0 && progress <= 1 ? { progress } : {}),
      ...(staleAfterMs !== null && staleAfterMs > 0 ? { staleAfterMs } : {}),
      ...(actions && actions.length > 0 ? { actions } : {}),
    };
  }
  if (raw.type === "list") {
    const source = Array.isArray(raw.items)
      ? raw.items
      : Array.isArray(raw.sections)
        ? raw.sections.flatMap((section) => (isObject(section) && Array.isArray(section.items) ? section.items : []))
        : [];
    const items: ViewListItem[] = [];
    for (const entry of source.slice(0, 50)) {
      if (!isObject(entry)) continue;
      const id = trimWords(entry.id, 64);
      const itemTitle = readTextValue(entry.title, 120);
      if (!id || !itemTitle) continue;
      const subtitle = readTextValue(entry.subtitle, 160);
      const icon = readIconValue(entry.icon);
      const actions = Array.isArray(entry.actions) ? entry.actions.map(readAction).filter((item): item is ViewAction => item !== null).slice(0, 1) : undefined;
      items.push({ id, title: itemTitle, ...(subtitle ? { subtitle } : {}), ...(icon ? { icon } : {}), ...(actions && actions.length > 0 ? { actions } : {}) });
    }
    return { type: "list", items };
  }
  if (raw.type === "controls") {
    const items = Array.isArray(raw.items) ? raw.items.slice(0, 12).map(readControl).filter((item): item is ViewControl => item !== null) : [];
    return items.length > 0 ? { type: "controls", items } : null;
  }
  const actions = Array.isArray(raw.actions) ? raw.actions.map(readAction).filter((item): item is ViewAction => item !== null).slice(0, 1) : undefined;
  return {
    type: "metric",
    value: title ?? "View",
    label: title ?? "View",
    tone: "neutral",
    ...(actions && actions.length > 0 ? { actions } : {}),
  };
}

export function readViewDocument(value: unknown): ViewDocument | null {
  if (!isObject(value) || value.protocol !== VIEW_PROTOCOL_VERSION) return null;
  const title = readTextValue(value.title, 80);
  const block = readBlock(value.block, title);
  if (!block) return null;
  const staleAfterMs = finite(value.staleAfterMs);
  const id = trimWords(value.id, 64);
  const safetyLevel = LEVELS.includes(value.safetyLevel as Level) ? (value.safetyLevel as Level) : undefined;
  return {
    protocol: VIEW_PROTOCOL_VERSION,
    ...(id ? { id } : {}),
    ...(title ? { title } : {}),
    ...(staleAfterMs !== null && staleAfterMs > 0 ? { staleAfterMs } : {}),
    ...(safetyLevel ? { safetyLevel } : {}),
    block,
  };
}

export function viewFromLegacyCard(card: Card): ViewDocument {
  if (card.kind === "status") {
    return {
      protocol: VIEW_PROTOCOL_VERSION,
      ...(card.title ? { title: card.title } : {}),
      ...(card.staleAfterMs ? { staleAfterMs: card.staleAfterMs } : {}),
      block: {
        type: "metric",
        value: card.value,
        label: card.title ?? "",
        ...(card.caption ? { caption: card.caption } : {}),
        ...(card.icon ? { icon: { name: card.icon } } : {}),
        tone: card.tone,
        ...(card.staleAfterMs ? { staleAfterMs: card.staleAfterMs } : {}),
      },
    };
  }
  if (card.kind === "list") {
    return {
      protocol: VIEW_PROTOCOL_VERSION,
      ...(card.title ? { title: card.title } : {}),
      ...(card.staleAfterMs ? { staleAfterMs: card.staleAfterMs } : {}),
      block: {
        type: "list",
        items: card.items.map((item) => ({
          id: item.id,
          title: item.title,
          ...(item.caption ? { subtitle: item.caption } : {}),
          ...(item.icon ? { icon: { name: item.icon } } : {}),
          ...(item.action
            ? {
                actions: [
                  {
                    id: item.action.method,
                    title: item.action.label,
                    primary: true,
                    dispatch: { kind: "callback", action: item.action.method },
                  },
                ],
              }
            : {}),
        })),
      },
    };
  }
  return {
    protocol: VIEW_PROTOCOL_VERSION,
    ...(card.title ? { title: card.title } : {}),
    ...(card.staleAfterMs ? { staleAfterMs: card.staleAfterMs } : {}),
    block: {
      type: "controls",
      items: card.controls.map((control) => {
        const action: ViewAction = { id: control.method, title: control.label, dispatch: { kind: "callback", action: control.method } };
        if (control.kind === "toggle") return { kind: "toggle", id: control.id, label: control.label, value: control.value, action };
        if (control.kind === "slider") return { kind: "slider", id: control.id, label: control.label, value: control.value, min: control.min, max: control.max, step: control.step, action };
        return { kind: "button", id: control.id, label: control.label, action };
      }),
    },
  };
}

export function viewToCompatCard(doc: ViewDocument, lang: "zh" | "en" = "zh"): Card | null {
  const title = resolveViewText(doc.title, lang) || undefined;
  const stale = doc.staleAfterMs ?? (doc.block.type === "metric" ? doc.block.staleAfterMs : undefined);
  const base = { ...(title ? { title } : {}), ...(stale ? { staleAfterMs: stale } : {}) };
  if (doc.block.type === "metric") {
    const icon = iconNameOf(doc.block.icon);
    const caption = resolveViewText(doc.block.caption, lang) || undefined;
    return {
      kind: "status",
      ...base,
      value: resolveViewText(doc.block.value, lang),
      ...(caption ? { caption } : {}),
      ...(icon ? { icon } : {}),
      tone: doc.block.tone ?? "neutral",
    };
  }
  if (doc.block.type === "list") {
    const items: ListItem[] = doc.block.items.map((item) => {
      const caption = resolveViewText(item.subtitle, lang) || undefined;
      const icon = iconNameOf(item.icon);
      const first = item.actions?.[0];
      const method = first?.dispatch.kind === "callback" ? first.dispatch.action : first?.dispatch.kind === "command" ? first.dispatch.command : undefined;
      return {
        id: item.id,
        title: resolveViewText(item.title, lang),
        ...(caption ? { caption } : {}),
        ...(icon ? { icon } : {}),
        ...(method && first ? { action: { method, label: resolveViewText(first.title, lang, first.id).slice(0, 24) } } : {}),
      };
    });
    return { kind: "list", ...base, items };
  }
  const controls: Control[] = [];
  for (const item of doc.block.items) {
    const method = item.action.dispatch.kind === "callback" ? item.action.dispatch.action : item.action.dispatch.kind === "command" ? item.action.dispatch.command : undefined;
    if (!method) continue;
    const label = resolveViewText(item.label, lang, item.id);
    if (item.kind === "toggle") controls.push({ kind: "toggle", id: item.id, label, method, value: item.value });
    else if (item.kind === "slider") controls.push({ kind: "slider", id: item.id, label, method, value: item.value, min: item.min, max: item.max, step: item.step });
    else controls.push({ kind: "button", id: item.id, label, method });
  }
  return controls.length > 0 ? { kind: "controls", ...base, controls } : null;
}

export function actionMethodOf(action: ViewAction): string | null {
  if (action.dispatch.kind === "callback") return action.dispatch.action;
  if (action.dispatch.kind === "command") return action.dispatch.command;
  return null;
}
