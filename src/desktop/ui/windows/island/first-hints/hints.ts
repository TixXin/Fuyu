import type { FirstHintId } from "../../../i18n/sections/island";
import type { SettingsFocusSection } from "../../settings/storage";

export type { FirstHintId };

export type HintSignal = "agent" | "message" | "tuck";

export type HintAction = { kind: "connectTools" } | { kind: "settings"; section: SettingsFocusSection };

export type HintContext = { pageSwipe: boolean; islandExpandShortcut: string };

export type HintSpec = {
  id: FirstHintId;
  signal?: HintSignal;
  afterOpens?: number;
  max: number;
  gapDays: number;
  action?: HintAction;
  when?: (context: HintContext) => boolean;
};

export type FirstHintsState = {
  dismissed: string[];
  shown: Record<string, number>;
  lastShownAt: number;
  opens: number;
  off: boolean;
};

export const EMPTY_FIRST_HINTS: FirstHintsState = { dismissed: [], shown: {}, lastShownAt: 0, opens: 0, off: false };

const DAY_MS = 86_400_000;
const MAX_OPENS = 10_000;
const MAX_IDS = 64;

function count(value: unknown) {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
}

function isId(value: unknown): value is string {
  return typeof value === "string" && /^[a-zA-Z][\w-]{0,40}$/.test(value);
}

export function normalizeFirstHints(value: unknown): FirstHintsState {
  if (!value || typeof value !== "object") return EMPTY_FIRST_HINTS;
  const raw = value as Record<string, unknown>;
  const dismissed = Array.isArray(raw.dismissed) ? [...new Set(raw.dismissed.filter(isId))].slice(0, MAX_IDS) : [];
  const shown: Record<string, number> = {};
  if (raw.shown && typeof raw.shown === "object") {
    for (const [id, times] of Object.entries(raw.shown as Record<string, unknown>).slice(0, MAX_IDS)) {
      if (isId(id) && count(times) > 0) shown[id] = count(times);
    }
  }
  return { dismissed, shown, lastShownAt: count(raw.lastShownAt), opens: Math.min(MAX_OPENS, count(raw.opens)), off: raw.off === true };
}

export function isRetired(state: FirstHintsState, spec: HintSpec) {
  return state.dismissed.includes(spec.id) || (state.shown[spec.id] ?? 0) >= spec.max;
}

export function sameLocalDay(a: number, b: number) {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

function rested(state: FirstHintsState, spec: HintSpec, now: number) {
  if (state.lastShownAt <= 0) return true;
  if (sameLocalDay(state.lastShownAt, now)) return false;
  return now - state.lastShownAt >= (spec.gapDays - 1) * DAY_MS;
}

export function dueHints(catalog: readonly HintSpec[], fired: ReadonlySet<HintSignal>, state: FirstHintsState, context: HintContext): HintSpec[] {
  return catalog.filter((spec) => {
    if (spec.when && !spec.when(context)) return false;
    if (spec.signal) return fired.has(spec.signal);
    return spec.afterOpens !== undefined && state.opens >= spec.afterOpens;
  });
}

export function nextFirstHint(state: FirstHintsState, due: readonly HintSpec[], now: number): HintSpec | null {
  if (state.off) return null;
  return due.find((spec) => !isRetired(state, spec) && rested(state, spec, now)) ?? null;
}

export function markFirstHintShown(state: FirstHintsState, id: string, now: number): FirstHintsState {
  return { ...state, shown: { ...state.shown, [id]: (state.shown[id] ?? 0) + 1 }, lastShownAt: now };
}

export function markFirstHintDismissed(state: FirstHintsState, id: string): FirstHintsState {
  return state.dismissed.includes(id) ? state : { ...state, dismissed: [...state.dismissed, id] };
}

export function markIslandOpened(state: FirstHintsState): FirstHintsState {
  return state.opens >= MAX_OPENS ? state : { ...state, opens: state.opens + 1 };
}

export function setFirstHintsOff(state: FirstHintsState, off: boolean): FirstHintsState {
  return { ...state, off };
}
