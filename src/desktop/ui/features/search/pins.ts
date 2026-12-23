import { usageKey, type SearchEntry } from "./match.ts";
import { isImeKey } from "../../lib/imeKey.ts";

export const MAX_PINS = 9;
const VERSION = 1;
const DIGIT_CODE = /^Digit([1-9])$/;
const DIGIT_KEY = /^([1-9])$/;

export type PinnedSearchItem = {
  source: string;
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  pinnedAt: number;
};

export type PinKeyEvent = {
  key: string;
  code?: string;
  altKey: boolean;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  repeat?: boolean;
  isComposing?: boolean;
};

export type PinItemResult = {
  pins: PinnedSearchItem[];
  added: boolean;
  full: boolean;
};

type PinTarget = Pick<SearchEntry, "source" | "id">;
type PinCandidate = Pick<SearchEntry, "source" | "id" | "title" | "subtitle" | "icon">;

function cleanText(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed ? trimmed : undefined;
}

export function normalizeSearchPins(raw: unknown): PinnedSearchItem[] {
  if (!raw || typeof raw !== "object" || (raw as { version?: unknown }).version !== VERSION) return [];
  const items = (raw as { items?: unknown }).items;
  if (!Array.isArray(items)) return [];
  const seen = new Set<string>();
  const clean: PinnedSearchItem[] = [];
  for (const item of items) {
    if (clean.length >= MAX_PINS) break;
    if (!item || typeof item !== "object") continue;
    const candidate = item as Record<string, unknown>;
    const source = cleanText(candidate.source);
    const id = cleanText(candidate.id);
    const title = cleanText(candidate.title);
    const pinnedAt = candidate.pinnedAt;
    if (!source || !id || !title || typeof pinnedAt !== "number" || !Number.isFinite(pinnedAt)) continue;
    const key = usageKey(source, id);
    if (seen.has(key)) continue;
    seen.add(key);
    const subtitle = cleanText(candidate.subtitle);
    const icon = cleanText(candidate.icon);
    clean.push({
      source,
      id,
      title,
      ...(subtitle ? { subtitle } : {}),
      ...(icon ? { icon } : {}),
      pinnedAt,
    });
  }
  return clean;
}

export function isPinned(pins: readonly PinnedSearchItem[], entry: PinTarget): boolean {
  const target = usageKey(entry.source, entry.id);
  return pins.some((item) => usageKey(item.source, item.id) === target);
}

export function pinItem(pins: readonly PinnedSearchItem[], entry: PinCandidate, now: number): PinItemResult {
  const source = cleanText(entry.source);
  const id = cleanText(entry.id);
  const title = cleanText(entry.title);
  if (!source || !id || !title) return { pins: [...pins], added: false, full: false };
  const subtitle = cleanText(entry.subtitle);
  const icon = cleanText(entry.icon);
  const target = usageKey(source, id);
  const existing = pins.findIndex((item) => usageKey(item.source, item.id) === target);
  if (existing >= 0) {
    const next = [...pins];
    next[existing] = {
      source,
      id,
      title,
      ...(subtitle ? { subtitle } : {}),
      ...(icon ? { icon } : {}),
      pinnedAt: pins[existing].pinnedAt,
    };
    return { pins: next, added: false, full: false };
  }
  if (pins.length >= MAX_PINS) return { pins: [...pins], added: false, full: true };
  const created: PinnedSearchItem = {
    source,
    id,
    title,
    ...(subtitle ? { subtitle } : {}),
    ...(icon ? { icon } : {}),
    pinnedAt: now,
  };
  return { pins: [...pins, created], added: true, full: false };
}

export function unpinItem(pins: readonly PinnedSearchItem[], target: PinTarget): PinnedSearchItem[] {
  const key = usageKey(target.source, target.id);
  return pins.filter((item) => usageKey(item.source, item.id) !== key);
}

export function reorderPins(pins: readonly PinnedSearchItem[], fromIndex: number, toIndex: number): PinnedSearchItem[] {
  if (!Number.isInteger(fromIndex) || !Number.isInteger(toIndex)) return [...pins];
  if (fromIndex < 0 || fromIndex >= pins.length || toIndex < 0 || toIndex >= pins.length || fromIndex === toIndex) {
    return [...pins];
  }
  const next = [...pins];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}

export function resolvePinnedItems(pins: readonly PinnedSearchItem[], catalog: readonly SearchEntry[]): PinnedSearchItem[] {
  if (pins.length === 0 || catalog.length === 0) return [...pins];
  const byKey = new Map(catalog.map((entry) => [usageKey(entry.source, entry.id), entry]));
  return pins.map((pin) => {
    const live = byKey.get(usageKey(pin.source, pin.id));
    if (!live) return pin;
    return {
      source: pin.source,
      id: pin.id,
      title: live.title,
      ...(live.subtitle ? { subtitle: live.subtitle } : {}),
      ...(live.icon ? { icon: live.icon } : {}),
      pinnedAt: pin.pinnedAt,
    };
  });
}

export function pinShortcutIndex(event: PinKeyEvent, mac: boolean): number | null {
  if (event.repeat || isImeKey(event)) return null;
  if (event.ctrlKey || event.shiftKey) return null;
  if (mac ? !event.metaKey || event.altKey : !event.altKey || event.metaKey) return null;
  const codeMatch = typeof event.code === "string" ? DIGIT_CODE.exec(event.code) : null;
  const keyMatch = codeMatch ?? DIGIT_KEY.exec(event.key);
  if (!keyMatch) return null;
  return Number(keyMatch[1]) - 1;
}

export function pinShortcutLabel(slotNumber: number, mac: boolean): string {
  return mac ? `⌘${slotNumber}` : `Alt+${slotNumber}`;
}

export function pinShortcutRangeLabel(mac: boolean): string {
  return mac ? "⌘1–9" : "Alt+1–9";
}
