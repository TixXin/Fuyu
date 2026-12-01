import { readJson, readString, writeJson } from "../../lib/storage.ts";
import { normalizePicks, type IslandPicks } from "./island/runModel.ts";
import { normalizeMirrorLocal, parseMirror, type MirrorItem, type MirrorLocal } from "./mirror.ts";

export const ACTIONS_KEY = "fuyu-actions";
export const ACTIONS_LOCAL_KEY = "fuyu-actions-local";
export const ACTIONS_ISLAND_KEY = "fuyu-actions-island";

function announce(key: string, oldValue: string | null) {
  if (typeof window === "undefined" || typeof StorageEvent !== "function") return;
  window.dispatchEvent(new StorageEvent("storage", { key, oldValue, newValue: readString(key), storageArea: window.localStorage }));
}

export function loadMirror(): MirrorItem[] {
  return parseMirror(readString(ACTIONS_KEY));
}

export function saveMirror(items: readonly MirrorItem[]) {
  const before = readString(ACTIONS_KEY);
  if (writeJson(ACTIONS_KEY, items)) announce(ACTIONS_KEY, before);
}

export function loadMirrorLocal(): MirrorLocal {
  return normalizeMirrorLocal(readJson(ACTIONS_LOCAL_KEY));
}

export function saveMirrorLocal(local: MirrorLocal) {
  writeJson(ACTIONS_LOCAL_KEY, local);
}

export function subscribeMirror(listener: () => void): () => void {
  if (typeof window === "undefined") return () => undefined;
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === ACTIONS_KEY) listener();
  };
  window.addEventListener("storage", onStorage);
  return () => window.removeEventListener("storage", onStorage);
}

export function loadPicks(): IslandPicks {
  return normalizePicks(readJson(ACTIONS_ISLAND_KEY));
}

export function savePicks(picks: IslandPicks) {
  const before = readString(ACTIONS_ISLAND_KEY);
  if (writeJson(ACTIONS_ISLAND_KEY, normalizePicks(picks))) announce(ACTIONS_ISLAND_KEY, before);
}

export function subscribeIsland(listener: () => void): () => void {
  if (typeof window === "undefined") return () => undefined;
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === ACTIONS_KEY || event.key === ACTIONS_ISLAND_KEY) listener();
  };
  window.addEventListener("storage", onStorage);
  return () => window.removeEventListener("storage", onStorage);
}
