import type { ActionConfirmInfo, ActionEntry, ActionRunResult, ActionSurfaceName } from "@fuyu/plugin-services";

export type Lang = "zh-CN" | "en";
export type ParamValue = string | number | boolean;
export type ParamValues = Record<string, ParamValue>;

export type ParamSpec = { id: string; label: string; type: "text" | "number" | "select" | "boolean"; options: string[]; value: ParamValue };

type PromptBase = { actionId: string; title: string; surface: ActionSurfaceName; input?: string; inputLost?: true; params?: ParamValues };

export type ActionPrompt =
  | (PromptBase & { kind: "params"; fields: ParamSpec[] })
  | (PromptBase & { kind: "secrets"; names: string[] })
  | (PromptBase & { kind: "confirm"; confirm: ActionConfirmInfo });

export type CardButton = "copy" | "paste" | "todo";

export type ActionCard =
  | { kind: "done"; key: string; actionId: string; title: string; text: string; buttons: CardButton[]; ai: { local: boolean } | null }
  | { kind: "failed"; key: string; actionId: string; title: string; step: number; type: string; code: string; message: string; plugin: string | null };

export type IslandPicks = { dock: string[]; widget: string[] };

export const DOCK_MAX = 4;
export const WIDGET_MAX = 12;
const BUTTONS: readonly CardButton[] = ["copy", "paste", "todo"];
const PARAM_TYPES = new Set(["text", "number", "select", "boolean"]);

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export const langOf = (locale: string): Lang => (locale === "en" ? "en" : "zh-CN");

export function textOf(value: unknown, lang: Lang): string {
  if (typeof value === "string") return value;
  if (!isObject(value)) return "";
  const other: Lang = lang === "en" ? "zh-CN" : "en";
  const pick = value[lang] ?? value[other];
  return typeof pick === "string" ? pick : "";
}

export function authorLine(confirm: ActionConfirmInfo, lang: Lang, text: { madeBy: (plugin: string) => string; changedBy: (plugin: string) => string }): string | null {
  const by = confirm.by;
  if (!by) return null;
  const name = textOf(by.name, lang).trim() || by.plugin;
  return by.changed ? text.changedBy(name) : text.madeBy(name);
}

export function titleOf(doc: unknown, lang: Lang, fallback = ""): string {
  const title = isObject(doc) ? textOf(doc.title, lang).trim() : "";
  return title || fallback;
}

export function iconOf(doc: unknown): string | null {
  return isObject(doc) && typeof doc.icon === "string" && doc.icon !== "" ? doc.icon : null;
}

export function paramSpec(raw: unknown, lang: Lang): ParamSpec | null {
  if (!isObject(raw) || typeof raw.id !== "string" || !PARAM_TYPES.has(String(raw.type))) return null;
  const type = raw.type as ParamSpec["type"];
  const options = Array.isArray(raw.options) ? raw.options.filter((item): item is string => typeof item === "string") : [];
  const fallback: ParamValue = type === "boolean" ? false : type === "select" ? (options[0] ?? "") : "";
  const value = typeof raw.value === "string" || typeof raw.value === "number" || typeof raw.value === "boolean" ? raw.value : fallback;
  return { id: raw.id, label: textOf(raw.label, lang) || raw.id, type, options, value };
}

export function promptOf(result: ActionRunResult, context: { title: string; surface: ActionSurfaceName; params?: ParamValues }, lang: Lang): ActionPrompt | null {
  const base: PromptBase = { actionId: result.actionId, title: context.title, surface: context.surface };
  if (typeof result.input === "string") base.input = result.input;
  else if (result.input !== undefined && result.input !== null) base.inputLost = true;
  if (context.params) base.params = context.params;
  if (result.state === "needs-params") {
    const fields = (result.params ?? []).map((raw) => paramSpec(raw, lang)).filter((field): field is ParamSpec => field !== null);
    return fields.length > 0 ? { ...base, kind: "params", fields } : null;
  }
  if (result.state === "needs-secrets") {
    const names = (result.secrets ?? []).filter((name) => typeof name === "string" && name !== "");
    return names.length > 0 ? { ...base, kind: "secrets", names } : null;
  }
  if (result.state === "needs-confirm" && result.confirm) return { ...base, kind: "confirm", confirm: result.confirm };
  return null;
}

export type ParamDraft = Record<string, string | boolean>;

export function draftOf(fields: readonly ParamSpec[]): ParamDraft {
  return Object.fromEntries(fields.map((field) => [field.id, field.type === "boolean" ? field.value === true : String(field.value)]));
}

export function paramValuesOf(fields: readonly ParamSpec[], draft: ParamDraft): { values: ParamValues; bad: string[] } {
  const values: ParamValues = {};
  const bad: string[] = [];
  for (const field of fields) {
    const raw = draft[field.id] ?? (field.type === "boolean" ? false : "");
    if (field.type === "boolean") values[field.id] = raw === true;
    else if (field.type === "number") {
      const number = typeof raw === "string" && raw.trim() !== "" ? Number(raw) : NaN;
      if (Number.isFinite(number)) values[field.id] = number;
      else bad.push(field.id);
    } else values[field.id] = String(raw);
  }
  return { values, bad };
}

export function cardOf(result: ActionRunResult, title: string, lang: Lang): ActionCard | null {
  if (result.state === "failed" && result.error) {
    const plugin = typeof result.error.data?.plugin === "string" ? result.error.data.plugin : null;
    return { kind: "failed", key: result.runId, actionId: result.actionId, title, step: result.error.step, type: result.error.type, code: result.error.code, message: result.error.message, plugin };
  }
  if (result.state !== "done") return null;
  const shown = result.shown.filter((item) => textOf(item.text, lang).trim() !== "");
  if (shown.length === 0) return null;
  const text = shown.map((item) => textOf(item.text, lang)).join("\n\n");
  const buttons = BUTTONS.filter((button) => shown.some((item) => item.actions.includes(button)));
  return { kind: "done", key: result.runId, actionId: result.actionId, title, text, buttons, ai: result.ai };
}

export function isIslandAction(entry: ActionEntry): boolean {
  return entry.available && (entry as { enabled?: boolean }).enabled !== false && entry.summary.surfaces.includes("island");
}

function idList(raw: unknown, max: number): string[] {
  if (!Array.isArray(raw)) return [];
  return [...new Set(raw.filter((id): id is string => typeof id === "string" && id !== ""))].slice(0, max);
}

export function normalizePicks(raw: unknown): IslandPicks {
  const value = isObject(raw) ? raw : {};
  return { dock: idList(value.dock, DOCK_MAX), widget: idList(value.widget, WIDGET_MAX) };
}

export function livePicks(picks: IslandPicks, known: ReadonlySet<string>): IslandPicks {
  if (known.size === 0) return picks;
  return { dock: picks.dock.filter((id) => known.has(id)), widget: picks.widget.filter((id) => known.has(id)) };
}

export function togglePick(list: readonly string[], id: string, max: number): string[] | null {
  if (list.includes(id)) return list.filter((item) => item !== id);
  return list.length >= max ? null : [...list, id];
}

export function firstLine(text: string, max = 80): string {
  const line = text.trim().split(/\r\n|\r|\n/, 1)[0] ?? "";
  const chars = Array.from(line);
  return chars.length > max ? `${chars.slice(0, max - 1).join("")}…` : line;
}
