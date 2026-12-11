import { readJson, readString, writeJson } from "../storage.ts";
import { STORAGE_MIRROR_KEY, STORAGE_MIRROR_LOCAL_KEY, normalizeStorageLocal, parseStorageMirror, type StorageItem, type StorageLocal } from "./mirror.ts";

const listeners = new Set<() => void>();

function announce(key: string, oldValue: string | null) {
  for (const listener of listeners) listener();
  if (typeof window === "undefined" || typeof StorageEvent !== "function") return;
  window.dispatchEvent(new StorageEvent("storage", { key, oldValue, newValue: readString(key), storageArea: window.localStorage }));
}

export function loadStorageMirror(): StorageItem[] {
  return parseStorageMirror(readString(STORAGE_MIRROR_KEY));
}

export function saveStorageMirror(items: readonly StorageItem[]) {
  const before = readString(STORAGE_MIRROR_KEY);
  if (writeJson(STORAGE_MIRROR_KEY, items)) announce(STORAGE_MIRROR_KEY, before);
}

export function loadStorageLocal(): StorageLocal {
  return normalizeStorageLocal(readJson(STORAGE_MIRROR_LOCAL_KEY));
}

export function saveStorageLocal(local: StorageLocal) {
  writeJson(STORAGE_MIRROR_LOCAL_KEY, local);
}

export function subscribeStorageMirror(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === STORAGE_MIRROR_KEY) listener();
  };
  listeners.add(listener);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}
