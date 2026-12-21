import { useSyncExternalStore } from "react";
import type { ClientEntry } from "@fuyu/plugin-base/client";
import { slotWindow, type SlotRegistry, type SlotRule } from "@fuyu/plugin-base/client/slots";
import { canDeclareSlotPoint, LEGACY_SLOT_OWNERS, SLOT_PROPS, SLOT_SURFACES, SLOTS, type SlotName } from "@fuyu/plugin-base/protocol";

export type SlotSurface = "island" | "desktop" | "settings" | "plugin-window" | "side-dock" | "clipboard";
export type SlotWindow = "island" | "desktop" | "settings" | "plugin-window" | "clipboard";

export interface DeclaredSlotPoint extends SlotRule {
  readonly surface: SlotSurface;
  readonly owner: string;
  readonly official?: boolean;
  readonly active?: boolean;
  readonly props?: readonly string[];
}

export const WINDOW_SURFACES: Readonly<Record<SlotWindow, readonly SlotSurface[]>> = Object.freeze({
  island: Object.freeze<SlotSurface[]>(["island", "side-dock", "desktop"]),
  desktop: Object.freeze<SlotSurface[]>(["desktop", "island", "side-dock"]),
  settings: Object.freeze<SlotSurface[]>(["settings"]),
  "plugin-window": Object.freeze<SlotSurface[]>(["plugin-window"]),
  clipboard: Object.freeze<SlotSurface[]>(["clipboard"]),
});

const SURFACE_TO_WINDOW: Readonly<Record<SlotSurface, SlotWindow>> = Object.freeze({
  island: "island",
  "side-dock": "island",
  desktop: "desktop",
  settings: "settings",
  "plugin-window": "plugin-window",
  clipboard: "clipboard",
});

const KNOWN_SURFACES = new Set<string>(Object.keys(SURFACE_TO_WINDOW));
const EMPTY_PROPS_LIST: readonly string[] = Object.freeze([]);
const SLOT_NAMES = Object.keys(SLOTS) as SlotName[];

let declared = new Map<string, DeclaredSlotPoint>();
let snapshot: Readonly<Record<string, DeclaredSlotPoint>> = Object.freeze({});
const listeners = new Set<() => void>();
const syncedCleanup = new Map<string, () => void>();

function notify() {
  for (const listener of [...listeners]) {
    try {
      listener();
    } catch {}
  }
}

export function isSlotSurface(value: unknown): value is SlotSurface {
  return typeof value === "string" && KNOWN_SURFACES.has(value);
}

export function windowForSurface(surface: string | null | undefined): SlotWindow {
  return isSlotSurface(surface) ? SURFACE_TO_WINDOW[surface] : "island";
}

export function builtinRulesForWindow(window: SlotWindow): Record<string, SlotRule> {
  const surfaces = WINDOW_SURFACES[window];
  const entries: Array<[string, SlotRule]> = [];
  for (const name of SLOT_NAMES) {
    const surface = SLOT_SURFACES[name] as SlotSurface;
    if (!surfaces.includes(surface)) continue;
    entries.push([
      name,
      {
        ...SLOTS[name],
        surface,
        props: SLOT_PROPS[name] ?? EMPTY_PROPS_LIST,
        ...(name === "plugin-window.view/v1" ? { keyByOwner: true } : {}),
      },
    ]);
  }
  return Object.fromEntries(entries);
}

export function slotSurfaceOf(name: string, registry?: SlotRegistry): SlotSurface | null {
  const ruleSurface = registry?.rule(name)?.surface;
  if (isSlotSurface(ruleSurface)) return ruleSurface;
  const declaredSurface = declared.get(name)?.surface;
  if (isSlotSurface(declaredSurface)) return declaredSurface;
  if (Object.prototype.hasOwnProperty.call(SLOT_SURFACES, name)) {
    const builtinSurface = SLOT_SURFACES[name as SlotName];
    if (isSlotSurface(builtinSurface)) return builtinSurface;
  }
  const guessed = slotWindow(name);
  return isSlotSurface(guessed) ? guessed : null;
}

export function slotPropsAllowlist(name: string, registry?: SlotRegistry): readonly string[] {
  const ruleProps = registry?.rule(name)?.props;
  if (Array.isArray(ruleProps)) return ruleProps;
  const declaredProps = declared.get(name)?.props;
  if (Array.isArray(declaredProps)) return declaredProps;
  if (Object.prototype.hasOwnProperty.call(SLOT_PROPS, name)) return SLOT_PROPS[name as SlotName];
  return EMPTY_PROPS_LIST;
}

function isLegacyGranted(owner: string, slotName: string, official: boolean): boolean {
  if (!official) return false;
  const allowed = LEGACY_SLOT_OWNERS[slotName];
  return Array.isArray(allowed) && allowed.includes(owner);
}

export function updateDeclaredSlotPoints(
  next: Record<string, Partial<DeclaredSlotPoint>> | null | undefined,
  registries?: Partial<Record<SlotWindow, SlotRegistry>>,
) {
  const nextMap = new Map<string, DeclaredSlotPoint>();
  if (next && typeof next === "object") {
    for (const [slotName, spec] of Object.entries(next)) {
      if (!spec || typeof spec !== "object" || !isSlotSurface(spec.surface) || typeof spec.owner !== "string" || !spec.owner) continue;
      const official = spec.official === true;
      if (!canDeclareSlotPoint(spec.owner, slotName, { official })) continue;
      nextMap.set(slotName, {
        ...spec,
        surface: spec.surface,
        owner: spec.owner,
        official,
        active: spec.active !== false,
        props: Array.isArray(spec.props) ? [...spec.props] : EMPTY_PROPS_LIST,
      });
    }
  }
  const prevSnapshot = JSON.stringify([...declared.entries()]);
  const nextSnapshot = JSON.stringify([...nextMap.entries()]);
  if (registries) {
    for (const [key, undefine] of [...syncedCleanup.entries()]) {
      const [win, slotName] = key.split("\0") as [SlotWindow, string];
      const spec = nextMap.get(slotName);
      const reg = registries[win];
      if (!spec || spec.active === false || !WINDOW_SURFACES[win]?.includes(spec.surface)) {
        syncedCleanup.delete(key);
        undefine();
      } else if (reg && !reg.rule(slotName)) {
        syncedCleanup.delete(key);
      }
    }
    for (const [slotName, spec] of nextMap.entries()) {
      if (spec.active === false) continue;
      const isBuiltinName = Object.prototype.hasOwnProperty.call(SLOTS, slotName);
      if (isBuiltinName && !isLegacyGranted(spec.owner, slotName, Boolean(spec.official))) continue;
      for (const [win, registry] of Object.entries(registries) as Array<[SlotWindow, SlotRegistry | undefined]>) {
        if (!registry || !WINDOW_SURFACES[win].includes(spec.surface)) continue;
        const existing = registry.rule(slotName);
        if (existing && !existing.owner && !isLegacyGranted(spec.owner, slotName, Boolean(spec.official))) continue;
        if (existing && existing.owner === spec.owner) continue;
        if (existing && existing.owner && existing.owner !== spec.owner) continue;
        const key = `${win}\0${slotName}`;
        try {
          const undefine = registry.define(slotName, {
            surface: spec.surface,
            owner: spec.owner,
            official: Boolean(spec.official),
            keyByOwner: true,
            kind: spec.kind ?? "list",
            perPlugin: spec.perPlugin ?? 4,
            ...(spec.max !== undefined ? { max: spec.max } : {}),
            ...(spec.groupBy !== undefined ? { groupBy: spec.groupBy } : {}),
            ...(spec.accepts !== undefined ? { accepts: spec.accepts } : {}),
            ...(spec.meta !== undefined ? { meta: spec.meta } : {}),
            props: spec.props ?? EMPTY_PROPS_LIST,
            ...(spec.permission !== undefined ? { permission: spec.permission } : {}),
          } as SlotRule);
          syncedCleanup.set(key, undefine);
        } catch {}
      }
    }
  }
  if (prevSnapshot === nextSnapshot) return;
  declared = nextMap;
  snapshot = Object.freeze(Object.fromEntries(nextMap.entries()));
  notify();
}

export function declaredSlotPoints(): Readonly<Record<string, DeclaredSlotPoint>> {
  return snapshot;
}

export function declaredSlotPointsOfOwner(owner: string, surface?: SlotSurface): string[] {
  if (!owner) return [];
  const names: string[] = [];
  for (const [slotName, spec] of declared.entries()) {
    if (spec.owner !== owner || spec.active === false) continue;
    if (surface && spec.surface !== surface) continue;
    names.push(slotName);
  }
  return names;
}

export function subscribeSlotPoints(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useDeclaredSlotPoints(): Readonly<Record<string, DeclaredSlotPoint>> {
  return useSyncExternalStore(subscribeSlotPoints, declaredSlotPoints, declaredSlotPoints);
}

export function selectWindowClients(
  clients: readonly ClientEntry[],
  window: SlotWindow,
  _registry?: SlotRegistry,
): ClientEntry[] {
  return clients.filter((entry) => entry.window === window);
}

export function resetDeclaredSlotPointsForTests() {
  for (const undefine of syncedCleanup.values()) undefine();
  syncedCleanup.clear();
  declared = new Map();
  snapshot = Object.freeze({});
  notify();
}
