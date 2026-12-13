import { VIEW_RESERVED_SHORTCUTS } from "@fuyu/plugin-services";
import type {
  CommandView,
  CommandViewPatch,
  FormView,
  GridView,
  ListView,
  TypedPayload,
  ViewAction,
  ViewFormField,
  ViewGridItem,
  ViewListItem,
  ViewText,
} from "@fuyu/plugin-services";

export type ViewLocale = "zh-CN" | "en";
export type FormValue = string | number | boolean | null;

export type ViewRow =
  | { kind: "list"; section: string | null; item: ViewListItem }
  | { kind: "grid"; section: string | null; item: ViewGridItem };

export type ViewGroup = { key: string; title: string; rows: ViewRow[]; start: number };

export function textOf(value: ViewText | undefined | null, locale: ViewLocale): string {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object") return "";
  return value[locale] ?? value["zh-CN"] ?? value.en ?? "";
}

export function hostFilters(view: ListView | GridView): boolean {
  return view.searchBar?.filtering !== "plugin";
}

function matches(item: ViewListItem | ViewGridItem, tokens: string[], locale: ViewLocale): boolean {
  if (tokens.length === 0) return true;
  const hay = [textOf(item.title, locale), textOf(item.subtitle, locale), ...(item.keywords ?? [])].join("\n").toLowerCase();
  return tokens.every((token) => hay.includes(token));
}

export function groupsOf(view: ListView | GridView, query: string, locale: ViewLocale): ViewGroup[] {
  const tokens = hostFilters(view) ? query.trim().toLowerCase().split(/\s+/).filter(Boolean) : [];
  const groups: ViewGroup[] = [];
  let start = 0;
  view.sections.forEach((section, index) => {
    const sectionId = section.id ?? null;
    const items = (section.items as (ViewListItem | ViewGridItem)[]).filter((item) => matches(item, tokens, locale));
    if (items.length === 0) return;
    const rows = items.map((item) => (view.type === "list" ? { kind: "list", section: sectionId, item } : { kind: "grid", section: sectionId, item }) as ViewRow);
    groups.push({ key: `${index}:${sectionId ?? ""}`, title: textOf(section.title, locale), rows, start });
    start += rows.length;
  });
  return groups;
}

export function rowsOf(groups: readonly ViewGroup[]): ViewRow[] {
  return groups.flatMap((group) => group.rows);
}

export function actionsOf(view: CommandView, row: ViewRow | null): ViewAction[] {
  if (row) return row.item.actions ?? [];
  if (view.type === "detail" || view.type === "form") return view.actions ?? [];
  return [];
}

export function primaryOf(actions: readonly ViewAction[]): ViewAction | null {
  return actions.find((action) => action.primary) ?? actions[0] ?? null;
}

export function mergeViewPatch(view: CommandView, patch: CommandViewPatch): CommandView {
  if ("replace" in patch && patch.replace) return patch.replace;
  const { appendMarkdown, ...fields } = patch as Record<string, unknown> & { appendMarkdown?: unknown };
  const next = { ...view, ...fields, type: view.type } as CommandView;
  if (next.type === "detail" && typeof appendMarkdown === "string") return { ...next, markdown: `${next.markdown ?? ""}${appendMarkdown}` };
  return next;
}

export type ShortcutEvent = { key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean };

type Shortcut = { mod: boolean; shift: boolean; alt: boolean; key: string };

const KEY_NAMES: Readonly<Record<string, string>> = { enter: "enter", return: "enter", esc: "escape", escape: "escape", space: " ", tab: "tab", backspace: "backspace", delete: "delete" };

function parseShortcut(value: string): Shortcut | null {
  const parts = value.toLowerCase().split("+").map((part) => part.trim()).filter(Boolean);
  const key = parts.pop();
  if (!key) return null;
  const shortcut = { mod: false, shift: false, alt: false, key: KEY_NAMES[key] ?? key };
  for (const part of parts) {
    if (part === "mod" || part === "cmd" || part === "ctrl") shortcut.mod = true;
    else if (part === "shift") shortcut.shift = true;
    else if (part === "alt" || part === "option") shortcut.alt = true;
    else return null;
  }
  return shortcut;
}

const RESERVED = new Set(VIEW_RESERVED_SHORTCUTS.map((value) => JSON.stringify(parseShortcut(value))));

export function usableShortcut(value: string | undefined): boolean {
  if (!value) return false;
  const parsed = parseShortcut(value);
  return parsed !== null && !RESERVED.has(JSON.stringify(parsed));
}

export function matchesShortcut(event: ShortcutEvent, value: string | undefined, mac: boolean): boolean {
  if (!value || !usableShortcut(value)) return false;
  const shortcut = parseShortcut(value);
  if (!shortcut) return false;
  const mod = mac ? event.metaKey : event.ctrlKey;
  const key = event.key.toLowerCase();
  return mod === shortcut.mod && event.shiftKey === shortcut.shift && event.altKey === shortcut.alt && key === shortcut.key;
}

export function shortcutLabel(value: string | undefined, mac: boolean): string {
  const shortcut = value ? parseShortcut(value) : null;
  if (!shortcut) return "";
  const key = shortcut.key === "enter" ? (mac ? "↩" : "Enter") : shortcut.key === " " ? "Space" : shortcut.key.length === 1 ? shortcut.key.toUpperCase() : shortcut.key[0].toUpperCase() + shortcut.key.slice(1);
  if (mac) return `${shortcut.mod ? "⌘" : ""}${shortcut.alt ? "⌥" : ""}${shortcut.shift ? "⇧" : ""}${key}`;
  return [shortcut.mod ? "Ctrl" : "", shortcut.alt ? "Alt" : "", shortcut.shift ? "Shift" : "", key].filter(Boolean).join("+");
}

export function formValuesOf(view: FormView): Record<string, FormValue> {
  const values: Record<string, FormValue> = {};
  for (const field of view.fields) {
    const given = view.values?.[field.id];
    if (typeof given === "string" || typeof given === "number" || typeof given === "boolean") values[field.id] = given;
    else values[field.id] = field.type === "checkbox" ? false : field.type === "select" ? (field.options?.[0]?.value ?? "") : "";
  }
  return values;
}

export function missingField(fields: readonly ViewFormField[], values: Readonly<Record<string, FormValue>>): ViewFormField | null {
  return fields.find((field) => field.required && field.type !== "checkbox" && (values[field.id] === "" || values[field.id] === null || values[field.id] === undefined)) ?? null;
}

export function isWebLink(url: string): boolean {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function aspectRatio(aspect: GridView["aspect"]): string {
  return (aspect ?? "1").replace("/", " / ");
}

export function imageSrc(base: string, plugin: string, path: string): string | null {
  if (path.startsWith("data:image/")) return path;
  const match = /^@([^/]+)\/([^/]+)$/.exec(plugin);
  const segments = path.replace(/^\.\//, "").split("/");
  if (!match || segments.some((part) => part === "" || part === "." || part === "..") || /^[a-z]+:/i.test(path)) return null;
  return `${base}/packages/@${encodeURIComponent(match[1].toLowerCase())}/${encodeURIComponent(match[2])}/${segments.map(encodeURIComponent).join("/")}`;
}

export const DEFAULT_GRID_COLUMNS = 5;

export function safeColor(value: string): string | null {
  const color = value.trim();
  if (/^#[0-9a-f]{3,8}$/i.test(color)) return color;
  if (/^(rgb|rgba|hsl|hsla)\(\s*[-\d.%\s,/deg]+\)$/i.test(color)) return color;
  return /^[a-z]{3,20}$/i.test(color) ? color : null;
}

export function inferItemPayload(view: CommandView | null, row: ViewRow | null, locale: ViewLocale): TypedPayload | null {
  if (!view) return null;
  if (row?.item.payload) return row.item.payload;
  if (view.type === "detail" && view.payload) return view.payload;
  const actions = actionsOf(view, row);
  for (const action of actions) {
    if (action.openUrl && isWebLink(action.openUrl)) {
      return { type: "url", url: action.openUrl, text: action.openUrl };
    }
  }
  for (const action of actions) {
    if (typeof action.copy === "string" && action.copy.trim() !== "") {
      if (isWebLink(action.copy.trim())) {
        const url = action.copy.trim();
        return { type: "url", url, text: url };
      }
      return { type: "text/plain", text: action.copy };
    }
  }
  if (view.type === "detail" && view.markdown.trim() !== "") {
    return { type: "text/markdown", text: view.markdown };
  }
  if (row?.kind === "list" && row.item.detail?.markdown && row.item.detail.markdown.trim() !== "") {
    return { type: "text/markdown", text: row.item.detail.markdown };
  }
  if (row) {
    const title = textOf(row.item.title, locale).trim();
    if (title !== "") {
      if (isWebLink(title)) return { type: "url", url: title, text: title };
      return { type: "text/plain", text: title };
    }
  }
  return null;
}
