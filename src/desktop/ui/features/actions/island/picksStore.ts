import { useSyncExternalStore } from "react";
import type { MirrorItem } from "../mirror.ts";
import { loadMirror, loadPicks, savePicks, subscribeIsland } from "../storage.ts";
import { DOCK_MAX, livePicks, togglePick, WIDGET_MAX, type IslandPicks } from "./runModel.ts";

let picks: IslandPicks | null = null;
let mirror: MirrorItem[] | null = null;
const listeners = new Set<() => void>();
let off: (() => void) | null = null;

function notify() {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  off ??= subscribeIsland(() => {
    picks = null;
    mirror = null;
    notify();
  });
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) {
      off?.();
      off = null;
    }
  };
}

export function currentPicks(): IslandPicks {
  picks ??= livePicks(loadPicks(), new Set(currentMirror().map((item) => item.id)));
  return picks;
}

export function currentMirror(): MirrorItem[] {
  mirror ??= loadMirror();
  return mirror;
}

export function subscribePicks(listener: () => void): () => void {
  return subscribe(listener);
}

export function usePicks(): IslandPicks {
  return useSyncExternalStore(subscribe, currentPicks, currentPicks);
}

export function useMirrorDocs(): MirrorItem[] {
  return useSyncExternalStore(subscribe, currentMirror, currentMirror);
}

export function docOf(id: string): Record<string, unknown> | null {
  return currentMirror().find((item) => item.id === id)?.doc ?? null;
}

export function togglePlace(place: keyof IslandPicks, id: string): boolean {
  const now = currentPicks();
  const next = togglePick(now[place], id, place === "dock" ? DOCK_MAX : WIDGET_MAX);
  if (!next) return false;
  picks = { ...now, [place]: next };
  savePicks(picks);
  notify();
  return true;
}
