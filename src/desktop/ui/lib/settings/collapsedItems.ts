export type CollapsedZone = "left" | "center" | "right";
export type CollapsedPlacement = { id: string; zone: CollapsedZone; hidden?: boolean; shelf?: boolean };

export const COLLAPSED_ITEMS_KEY = "fuyu-collapsed-items";
export const COLLAPSED_OVERFLOW_KEY = "fuyu-collapsed-overflow";
const LAYOUT_VERSION = 1;

const DEFAULT_ORDER: readonly { id: string; zone: CollapsedZone }[] = [
  { id: "status-light", zone: "left" },
  { id: "center", zone: "center" },
  { id: "bar-clock", zone: "center" },
  { id: "unread", zone: "right" },
  { id: "mail", zone: "right" },
  { id: "update", zone: "right" },
  { id: "plugin:", zone: "right" },
  { id: "device-use", zone: "right" },
  { id: "shelf", zone: "right" },
  { id: "music", zone: "right" },
  { id: "usage:", zone: "right" },
  { id: "session-count", zone: "right" },
];

const HIDDEN_BY_DEFAULT: ReadonlySet<string> = new Set(["bar-clock", "battery", "peripheral-battery", "unread"]);

export const COLLAPSED_ITEM_PLUGINS: Readonly<Record<string, string>> = {
  center: "center-pattern",
  "bar-clock": "system-widgets",
  battery: "system-widgets",
  "peripheral-battery": "peripheral-battery",
  unread: "messages",
  mail: "messages",
  update: "updater",
  "device-use": "device-use",
  "caps-lock": "caps-lock",
  shelf: "file-shelf",
  music: "music",
  "session-count": "agents",
  timer: "timer",
};

export function filterCollapsedItemEntries(
  entries: readonly (readonly [string, string])[],
  disabledPluginIds: ReadonlySet<string> | readonly string[],
  mailEnabled = true,
): [string, string][] {
  const off = new Set(disabledPluginIds);
  return entries.filter(([id]) => {
    if (id === "mail" && !mailEnabled) return false;
    const owner = COLLAPSED_ITEM_PLUGINS[id];
    return !owner || !off.has(owner);
  }).map(([id, label]) => [id, label]);
}

function defaultSlot(id: string) {
  const index = DEFAULT_ORDER.findIndex((entry) => (entry.id.endsWith(":") ? id.startsWith(entry.id) : entry.id === id));
  return index < 0 ? { rank: DEFAULT_ORDER.length, zone: "right" as const } : { rank: index, zone: DEFAULT_ORDER[index].zone };
}

const isPlacement = (value: unknown): value is CollapsedPlacement =>
  typeof value === "object" && value !== null
  && typeof (value as CollapsedPlacement).id === "string"
  && ((value as CollapsedPlacement).zone === "left" || (value as CollapsedPlacement).zone === "center" || (value as CollapsedPlacement).zone === "right");

export function loadCollapsedPlacements(): CollapsedPlacement[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(COLLAPSED_ITEMS_KEY) ?? "null");
    if (typeof value !== "object" || value === null || (value as { version?: unknown }).version !== LAYOUT_VERSION) return [];
    const items = (value as { items?: unknown }).items;
    if (!Array.isArray(items)) return [];
    const seen = new Set<string>();
    return items.filter(isPlacement).filter(({ id }) => !seen.has(id) && Boolean(seen.add(id)))
      .map(({ id, zone, hidden, shelf }) => ({ id, zone, ...(hidden ? { hidden: true } : {}), ...(shelf === true ? { shelf: true } : {}) }));
  } catch {
    return [];
  }
}

export function saveCollapsedPlacements(placements: readonly CollapsedPlacement[]) {
  if (placements.length === 0) localStorage.removeItem(COLLAPSED_ITEMS_KEY);
  else localStorage.setItem(COLLAPSED_ITEMS_KEY, JSON.stringify({ version: LAYOUT_VERSION, items: placements }));
}

export function arrangeCollapsedItems(offered: readonly string[], saved: readonly CollapsedPlacement[]): CollapsedPlacement[] {
  const result = [...saved];
  const known = new Set(saved.map(({ id }) => id));
  for (const id of offered) {
    if (known.has(id)) continue;
    known.add(id);
    const { rank, zone } = defaultSlot(id);
    let after = -1;
    let afterRank = -1;
    result.forEach((placement, index) => {
      const other = defaultSlot(placement.id).rank;
      if (placement.zone === zone && other <= rank && other >= afterRank) [after, afterRank] = [index, other];
    });
    const firstOfZone = result.findIndex((placement) => placement.zone === zone);
    const firstRight = result.findIndex((placement) => placement.zone === "right");
    const fallbackAt = zone === "left" ? 0 : zone === "center" ? (firstRight >= 0 ? firstRight : result.length) : result.length;
    const at = after >= 0 ? after + 1 : firstOfZone >= 0 ? firstOfZone : fallbackAt;
    result.splice(at, 0, HIDDEN_BY_DEFAULT.has(id) ? { id, zone, hidden: true } : { id, zone });
  }
  return result;
}

export function zoneIds(placements: readonly CollapsedPlacement[], zone: CollapsedZone, offered: readonly string[]) {
  const present = new Set(offered);
  return placements.filter((placement) => placement.zone === zone && !placement.hidden && !placement.shelf && present.has(placement.id)).map(({ id }) => id);
}

export function shelfIds(placements: readonly CollapsedPlacement[], offered: readonly string[]) {
  const present = new Set(offered);
  return placements.filter((placement) => placement.shelf && !placement.hidden && present.has(placement.id)).map(({ id }) => id);
}

const unplacedDefault = (placements: readonly CollapsedPlacement[], id: string) =>
  HIDDEN_BY_DEFAULT.has(id) && !placements.some((placement) => placement.id === id);

export function isCollapsedItemHidden(placements: readonly CollapsedPlacement[], id: string) {
  return unplacedDefault(placements, id) || placements.some((placement) => placement.id === id && placement.hidden);
}

export function isCollapsedItemOffBar(placements: readonly CollapsedPlacement[], id: string) {
  return unplacedDefault(placements, id) || placements.some((placement) => placement.id === id && (placement.hidden === true || placement.shelf === true));
}

export function moveCollapsedItem(placements: readonly CollapsedPlacement[], id: string, step: -1 | 1, listed: readonly string[]) {
  const index = placements.findIndex((placement) => placement.id === id);
  if (index < 0) return [...placements];
  const shown = new Set(listed);
  const zone = placements[index].zone;
  let target = index + step;
  while (target >= 0 && target < placements.length && (placements[target].zone !== zone || !shown.has(placements[target].id))) target += step;
  if (target < 0 || target >= placements.length) return [...placements];
  const next = [...placements];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

export function setCollapsedItemZone(placements: readonly CollapsedPlacement[], id: string, zone: CollapsedZone) {
  const item = placements.find((placement) => placement.id === id);
  if (!item || item.zone === zone) return [...placements];
  const rest = placements.filter((placement) => placement.id !== id);
  const lastOfZone = rest.map((placement) => placement.zone).lastIndexOf(zone);
  const firstRight = rest.findIndex((placement) => placement.zone === "right");
  const fallbackAt = zone === "left" ? 0 : zone === "center" ? (firstRight >= 0 ? firstRight : rest.length) : rest.length;
  const at = lastOfZone >= 0 ? lastOfZone + 1 : fallbackAt;
  rest.splice(at, 0, { ...item, zone });
  return rest;
}

export function setCollapsedItemHidden(placements: readonly CollapsedPlacement[], id: string, hidden: boolean) {
  return placements.map((placement) => (placement.id !== id ? placement : hidden ? { ...placement, hidden: true } : { id: placement.id, zone: placement.zone, ...(placement.shelf ? { shelf: true } : {}) }));
}

export function placeCollapsedItem(placements: readonly CollapsedPlacement[], id: string) {
  return setCollapsedItemHidden(arrangeCollapsedItems([id], placements), id, false);
}

export function setCollapsedItemShelf(placements: readonly CollapsedPlacement[], id: string, shelf: boolean) {
  return placements.map((placement) => (placement.id !== id ? placement : shelf ? { ...placement, shelf: true } : { id: placement.id, zone: placement.zone, ...(placement.hidden ? { hidden: true } : {}) }));
}

export function loadCollapsedOverflow(): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(COLLAPSED_OVERFLOW_KEY) ?? "null");
    return Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : [];
  } catch {
    return [];
  }
}

export function saveCollapsedOverflow(ids: readonly string[]) {
  const next = ids.length === 0 ? null : JSON.stringify(ids);
  if (localStorage.getItem(COLLAPSED_OVERFLOW_KEY) === next) return;
  if (next === null) localStorage.removeItem(COLLAPSED_OVERFLOW_KEY);
  else localStorage.setItem(COLLAPSED_OVERFLOW_KEY, next);
}
