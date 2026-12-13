import { readViewDocument, viewFromLegacyCard, viewToCompatCard, type ViewDocument } from "./viewProtocol.ts";

export type Level = "read" | "write" | "control";
export type Allowed = Record<Level, boolean>;
export type Title = { "zh-CN"?: string; en?: string } | null;
export type Target = { plugin: string; surface: string };
export type Tone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";

export type StatusCard = { kind: "status"; title?: string; value: string; caption?: string; icon?: string; tone: Tone; staleAfterMs?: number };
export type ListItem = { id: string; title: string; caption?: string; icon?: string; action?: { method: string; label: string } };
export type ListCard = { kind: "list"; title?: string; items: ListItem[]; staleAfterMs?: number };
export type Control =
  | { kind: "button"; id: string; label: string; method: string }
  | { kind: "toggle"; id: string; label: string; method: string; value: boolean }
  | { kind: "slider"; id: string; label: string; method: string; value: number; min: number; max: number; step: number };
export type ControlsCard = { kind: "controls"; title?: string; controls: Control[]; staleAfterMs?: number };
export type Card = StatusCard | ListCard | ControlsCard;

export type SurfaceError = { code: string; message: string };
export type SurfaceInfo = Target & { title: Title; card: Card | null; view?: ViewDocument | null; methods: { name: string; level: Level }[]; events: string[]; allowed: Allowed; updatedAt: number | null; error: SurfaceError | null };
export type AuditEntry = { at: number; device: string; plugin: string; level: Level; method: string; outcome: string };

export const BUILTINS = {
  clipboard: { plugin: "builtin:clipboard", surface: "clipboard" },
  media: { plugin: "builtin:media", surface: "media" },
  system: { plugin: "builtin:system", surface: "system" },
  timers: { plugin: "builtin:timers", surface: "timers" },
  files: { plugin: "builtin:file-shelf", surface: "files" },
  actions: { plugin: "builtin:actions", surface: "actions" },
  desktop: { plugin: "builtin:desktop", surface: "desktop" },
} as const;

const LEVELS: Level[] = ["read", "write", "control"];
const TONES: Tone[] = ["neutral", "accent", "success", "warning", "danger", "info"];

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const words = (value: unknown, max: number) => (typeof value === "string" && value.trim() ? value.slice(0, max) : undefined);
const finite = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? value : null);
const levelOf = (value: unknown): Level | null => (LEVELS.includes(value as Level) ? (value as Level) : null);

export const isBuiltin = (plugin: string) => plugin.startsWith("builtin:");
export const sameTarget = (a: Target, b: unknown) => isObject(b) && b.plugin === a.plugin && b.surface === a.surface;

function readControl(value: unknown): Control | null {
  if (!isObject(value)) return null;
  const id = words(value.id, 64);
  const label = words(value.label, 40);
  const method = words(value.method, 32);
  if (!id || !label || !method) return null;
  if (value.kind === "button") return { kind: "button", id, label, method };
  if (value.kind === "toggle") return { kind: "toggle", id, label, method, value: value.value === true };
  if (value.kind !== "slider") return null;
  const [current, min, max] = [finite(value.value), finite(value.min), finite(value.max)];
  if (current === null || min === null || max === null || min >= max) return null;
  const step = finite(value.step);
  return { kind: "slider", id, label, method, value: Math.min(max, Math.max(min, current)), min, max, step: step && step > 0 ? step : (max - min) / 10 };
}

function readItem(value: unknown): ListItem | null {
  if (!isObject(value)) return null;
  const id = words(value.id, 64);
  const title = words(value.title, 120);
  if (!id || !title) return null;
  const action = isObject(value.action) && words(value.action.method, 32) && words(value.action.label, 24) ? { method: value.action.method as string, label: (value.action.label as string).slice(0, 24) } : undefined;
  const caption = words(value.caption, 160);
  const icon = words(value.icon, 32);
  return { id, title, ...(caption ? { caption } : {}), ...(icon ? { icon } : {}), ...(action ? { action } : {}) };
}

export function readCard(value: unknown): Card | null {
  const card = readCardBody(value);
  const stale = isObject(value) ? finite(value.staleAfterMs) : null;
  return card && stale !== null && stale > 0 ? { ...card, staleAfterMs: stale } : card;
}

function readCardBody(value: unknown): Card | null {
  if (!isObject(value)) return null;
  const title = words(value.title, 80);
  const head = title ? { title } : {};
  if (value.kind === "status") {
    const shown = words(value.value, 80);
    if (!shown) return null;
    const caption = words(value.caption, 160);
    const icon = words(value.icon, 32);
    return { kind: "status", ...head, value: shown, ...(caption ? { caption } : {}), ...(icon ? { icon } : {}), tone: TONES.includes(value.tone as Tone) ? (value.tone as Tone) : "neutral" };
  }
  if (value.kind === "list") {
    const items = Array.isArray(value.items) ? value.items.slice(0, 50).map(readItem).filter((item): item is ListItem => item !== null) : [];
    return { kind: "list", ...head, items };
  }
  if (value.kind === "controls") {
    const controls = Array.isArray(value.controls) ? value.controls.slice(0, 12).map(readControl).filter((item): item is Control => item !== null) : [];
    return controls.length ? { kind: "controls", ...head, controls } : null;
  }
  return null;
}

function readTitle(value: unknown): Title {
  if (!isObject(value)) return null;
  const zh = words(value["zh-CN"], 80);
  const en = words(value.en, 80);
  return zh || en ? { ...(zh ? { "zh-CN": zh } : {}), ...(en ? { en } : {}) } : null;
}

function readError(value: unknown): SurfaceError | null {
  if (!isObject(value) || typeof value.code !== "string") return null;
  return { code: value.code.slice(0, 32), message: typeof value.message === "string" ? value.message.slice(0, 200) : "" };
}

export function readSurfaces(listed: unknown): SurfaceInfo[] {
  const surfaces = isObject(listed) && Array.isArray(listed.surfaces) ? listed.surfaces : [];
  return surfaces.flatMap((item): SurfaceInfo[] => {
    if (!isObject(item) || typeof item.plugin !== "string" || typeof item.surface !== "string") return [];
    const methods = Array.isArray(item.methods) ? item.methods.flatMap((entry) => (isObject(entry) && typeof entry.name === "string" && levelOf(entry.level) ? [{ name: entry.name, level: levelOf(entry.level) as Level }] : [])) : [];
    const allowed = isObject(item.allowed) ? item.allowed : {};
    const parsedView = readViewDocument(item.view);
    const parsedCard = readCard(item.card) ?? (parsedView ? viewToCompatCard(parsedView) : null);
    const view = parsedView ?? (parsedCard ? viewFromLegacyCard(parsedCard) : null);
    return [{
      plugin: item.plugin,
      surface: item.surface,
      title: readTitle(item.title),
      card: parsedCard,
      view,
      methods,
      events: Array.isArray(item.events) ? item.events.filter((event): event is string => typeof event === "string") : [],
      allowed: { read: allowed.read === true, write: allowed.write === true, control: allowed.control === true },
      updatedAt: finite(item.updatedAt),
      error: readError(item.error),
    }];
  });
}

export function findSurface(surfaces: SurfaceInfo[] | null, target: Target): SurfaceInfo | undefined {
  return surfaces?.find((item) => item.plugin === target.plugin && item.surface === target.surface);
}

export function methodLevel(info: SurfaceInfo | undefined, method: string): Level | null {
  return info?.methods.find((item) => item.name === method)?.level ?? null;
}

export function canCall(info: SurfaceInfo | undefined, method: string): boolean {
  const level = methodLevel(info, method);
  return Boolean(info && level && info.allowed[level]);
}

export function levelsOf(info: SurfaceInfo): Level[] {
  return LEVELS.filter((level) => info.methods.some((method) => method.level === level) || (level === "read" && info.methods.length > 0));
}

export function titleText(title: Title, lang: "zh" | "en", fallback: string): string {
  return (lang === "zh" ? title?.["zh-CN"] ?? title?.en : title?.en ?? title?.["zh-CN"]) ?? fallback;
}

export function readAudit(value: unknown): AuditEntry[] {
  const entries = isObject(value) && Array.isArray(value.entries) ? value.entries : [];
  return entries.flatMap((entry): AuditEntry[] => {
    if (!isObject(entry) || typeof entry.plugin !== "string" || typeof entry.method !== "string" || !levelOf(entry.level)) return [];
    return [{ at: finite(entry.at) ?? 0, device: typeof entry.device === "string" ? entry.device : "", plugin: entry.plugin, level: levelOf(entry.level) as Level, method: entry.method, outcome: typeof entry.outcome === "string" ? entry.outcome : "failed" }];
  });
}

export function readAllowedAfterRevoke(value: unknown): Allowed | null {
  if (!isObject(value) || !isObject(value.allowed)) return null;
  return { read: value.allowed.read === true, write: value.allowed.write === true, control: value.allowed.control === true };
}

export type SurfaceErrorKey = "surfaceNotGranted" | "surfaceSystemOff" | "surfaceGone" | "surfaceBusy" | "surfaceOld" | "surfaceFailed";

export function surfaceErrorKey(code: string): SurfaceErrorKey {
  if (code === "NOT_GRANTED") return "surfaceNotGranted";
  if (code === "SYSTEM_NOT_GRANTED") return "surfaceSystemOff";
  if (code === "NOT_FOUND" || code === "UNKNOWN_SURFACE") return "surfaceGone";
  if (code === "RATE_LIMITED" || code === "LIMIT") return "surfaceBusy";
  if (code === "METHOD_NOT_FOUND" || code === "UNKNOWN_METHOD" || code === "NOT_DECLARED") return "surfaceOld";
  return "surfaceFailed";
}

export function changedTarget(event: unknown): (Target & { event: string; data: unknown }) | null {
  if (!isObject(event) || typeof event.plugin !== "string" || typeof event.surface !== "string" || typeof event.event !== "string") return null;
  return { plugin: event.plugin, surface: event.surface, event: event.event, data: event.data };
}
