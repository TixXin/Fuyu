import { useSyncExternalStore } from "react";
import type { ClientEntry, ClientStatus, DormantSlotEntry } from "@fuyu/plugin-base/client";
import { clientsSettled } from "./islandClients.ts";
import { slotSurfaceOf, windowForSurface, type SlotSurface } from "./slotPointsRegistry.ts";

export type ClientWaker = (plugin: string) => Promise<boolean>;

let entries: readonly DormantSlotEntry[] = [];
const listeners = new Set<() => void>();
const wakers = new Map<string, ClientWaker>();
const inflight = new Map<string, Promise<boolean>>();
const waking = new Set<string>();

function notify() {
  for (const listener of listeners) listener();
}

function sameEntries(next: readonly DormantSlotEntry[]): boolean {
  return next.length === entries.length && JSON.stringify(next) === JSON.stringify(entries);
}

export function updateDormantSlots(next: readonly DormantSlotEntry[]) {
  const list = Array.isArray(next) ? next : [];
  if (sameEntries(list)) return;
  entries = list;
  notify();
}

export function dormantSlots(): readonly DormantSlotEntry[] {
  return entries;
}

export function dormantSlotOf(plugin: string): DormantSlotEntry | null {
  return entries.find((entry) => entry.plugin === plugin) ?? null;
}

export function dormantSlotsForSurface(surface: SlotSurface, list: readonly DormantSlotEntry[] = entries): readonly DormantSlotEntry[] {
  const targetWindow = windowForSurface(surface);
  return list.filter(
    (entry) =>
      entry.windows.includes(surface) ||
      entry.slots.some((slot) => slotSurfaceOf(slot) === surface) ||
      (surface === "desktop" && Boolean(entry.desktopWidgets)) ||
      (entry.windows.includes(targetWindow) && entry.slots.length === 0 && targetWindow === surface),
  );
}

export function dormantDesktopWidgets(list: readonly DormantSlotEntry[] = entries): readonly DormantSlotEntry[] {
  return list.filter(
    (entry) =>
      entry.slots.some((slot) => slotSurfaceOf(slot) === "desktop" || slot === "island.widget/v1") ||
      Boolean(entry.desktopWidgets),
  );
}

export function dormantSectionOwners(list: readonly DormantSlotEntry[] = entries): ReadonlySet<string> {
  return new Set(
    list
      .filter((entry) => entry.slots.some((slot) => slot === "settings.section/v1" || (slotSurfaceOf(slot) === "settings" && slot !== "settings.runner/v1")))
      .map((entry) => entry.plugin),
  );
}

export function registerClientWaker(window: string, waker: ClientWaker): () => void {
  wakers.set(window, waker);
  return () => {
    if (wakers.get(window) === waker) wakers.delete(window);
  };
}

export function wakePluginClient(plugin: string, window: string): Promise<boolean> {
  if (!plugin) return Promise.resolve(false);
  const existing = inflight.get(plugin);
  if (existing) return existing;
  const waker = wakers.get(window) ?? wakers.values().next().value;
  if (!waker) return Promise.resolve(false);
  waking.add(plugin);
  notify();
  let call: Promise<boolean>;
  try {
    call = Promise.resolve(waker(plugin));
  } catch {
    call = Promise.resolve(false);
  }
  const promise = call
    .catch(() => false)
    .finally(() => {
      inflight.delete(plugin);
      waking.delete(plugin);
      notify();
    });
  inflight.set(plugin, promise);
  return promise;
}

export function isPluginWaking(plugin: string): boolean {
  return waking.has(plugin);
}

export function resetDormantSlotsForTests() {
  entries = [];
  wakers.clear();
  inflight.clear();
  waking.clear();
  notify();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function subscribeDormantSlots(listener: () => void): () => void {
  return subscribe(listener);
}

export function shouldRemoveDormantPlaceholder({
  wanted,
  hasRealItem,
  waking: pluginWaking,
  activeClients,
  loaderStatus,
  plugin,
  targetWindow = "island",
}: {
  wanted: boolean;
  hasRealItem: boolean;
  waking: boolean;
  activeClients: readonly ClientEntry[];
  loaderStatus: ReadonlyMap<string, ClientStatus>;
  plugin: string;
  targetWindow?: string;
}): boolean {
  if (wanted) return false;
  if (hasRealItem) return true;
  if (pluginWaking) return false;
  const hasTargetClient = activeClients.some((entry) => entry.plugin === plugin && entry.window === targetWindow);
  return !hasTargetClient || clientsSettled(plugin, activeClients, loaderStatus);
}

export function useDormantSlots(): readonly DormantSlotEntry[] {
  return useSyncExternalStore(subscribe, dormantSlots, dormantSlots);
}

export function usePluginWaking(plugin: string): boolean {
  return useSyncExternalStore(
    subscribe,
    () => waking.has(plugin),
    () => false,
  );
}
