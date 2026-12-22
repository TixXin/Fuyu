import { readString, writeString } from "../../lib/storage.ts";
import type { IslandEdge } from "./api.ts";
import type { IslandPage } from "./types";

export type IslandPositionScreen = { id: number; left: number; top?: number; width: number; scale: number };

export type IslandPosition = {
  x: number;
  y: number;
  edge?: IslandEdge;
  along?: number;
  taskbar?: true;
  screen?: IslandPositionScreen;
};

const ISLAND_EDGES: readonly IslandEdge[] = ["top", "left", "right", "bottom"];

export const ISLAND_POSITION_STORAGE_KEY = "fuyu-position";
export const ISLAND_LAST_PAGE_STORAGE_KEY = "fuyu-last-page";

function isIntegerBetween(value: unknown, min: number, max: number): value is number {
  return Number.isInteger(value) && (value as number) >= min && (value as number) <= max;
}

function readPositionScreen(value: unknown): IslandPositionScreen | null {
  const { id, left, top, width, scale } = (value ?? {}) as Partial<IslandPositionScreen>;
  if (!isIntegerBetween(id, 0, 0xffffffff) || !isIntegerBetween(left, -0x80000000, 0x7fffffff)) return null;
  if (top !== undefined && !isIntegerBetween(top, -0x80000000, 0x7fffffff)) return null;
  if (!isIntegerBetween(width, 1, 0x7fffffff)) return null;
  if (typeof scale !== "number" || !Number.isFinite(scale) || scale <= 0) return null;
  return top === undefined ? { id, left, width, scale } : { id, left, top, width, scale };
}

export function loadIslandPosition(): IslandPosition | null {
  const stored = window.localStorage.getItem(ISLAND_POSITION_STORAGE_KEY);

  if (!stored) {
    return null;
  }

  try {
    const position = JSON.parse(stored) as Partial<IslandPosition>;
    if (
      typeof position.x !== "number" ||
      typeof position.y !== "number" ||
      !Number.isFinite(position.x) ||
      !Number.isFinite(position.y)
    ) {
      return null;
    }

    const loaded: IslandPosition = { x: Math.round(position.x), y: Math.round(position.y) };
    if (position.edge && ISLAND_EDGES.includes(position.edge)) {
      loaded.edge = position.edge;
    }
    if (typeof position.along === "number" && position.along >= 0 && position.along <= 1) {
      loaded.along = position.along;
    }
    if (position.taskbar === true && loaded.edge === "bottom") {
      loaded.taskbar = true;
    }
    const screen = readPositionScreen(position.screen);
    if (screen) {
      loaded.screen = screen;
    }
    return loaded;
  } catch {
    return null;
  }
}

export function saveIslandPosition(position: IslandPosition) {
  window.localStorage.setItem(
    ISLAND_POSITION_STORAGE_KEY,
    JSON.stringify(position),
  );
}

export function clearIslandPosition() {
  window.localStorage.removeItem(ISLAND_POSITION_STORAGE_KEY);
}

export function loadLastIslandPage(): IslandPage | null {
  const stored = readString(ISLAND_LAST_PAGE_STORAGE_KEY)?.trim();
  return stored ? (stored as IslandPage) : null;
}

export function saveLastIslandPage(page: IslandPage) {
  writeString(ISLAND_LAST_PAGE_STORAGE_KEY, page);
}
