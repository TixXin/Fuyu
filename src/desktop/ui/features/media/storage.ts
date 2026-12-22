import { parseMusicSourcePriority, type KnownMediaSource } from "./sourcePriority.ts";

export type { KnownMediaSource };

export const MUSIC_SOURCE_PRIORITY_STORAGE_KEY = "fuyu-music-sources";
export const LAST_PLAYED_SOURCE_STORAGE_KEY = "fuyu-music-last-played";

export function loadLastPlayedSource(): string | null {
  try {
    return window.localStorage.getItem(LAST_PLAYED_SOURCE_STORAGE_KEY) || null;
  } catch {
    return null;
  }
}

export function saveLastPlayedSource(id: string | null) {
  try {
    if (id === null) window.localStorage.removeItem(LAST_PLAYED_SOURCE_STORAGE_KEY);
    else window.localStorage.setItem(LAST_PLAYED_SOURCE_STORAGE_KEY, id);
  } catch {
  }
}

export function loadMusicSourcePriority(): KnownMediaSource[] {
  try {
    const stored = window.localStorage.getItem(
      MUSIC_SOURCE_PRIORITY_STORAGE_KEY,
    );

    if (!stored) {
      return [];
    }

    return parseMusicSourcePriority(JSON.parse(stored), Date.now());
  } catch {
    return [];
  }
}

export function saveMusicSourcePriority(priority: KnownMediaSource[]) {
  try {
    window.localStorage.setItem(
      MUSIC_SOURCE_PRIORITY_STORAGE_KEY,
      JSON.stringify(priority),
    );
  } catch {
  }
}
