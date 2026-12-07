import { readJson, writeJson } from "../../lib/storage.ts";
import { MIN_SELECTION, type PixelRect } from "./selection.ts";

export const LAST_REGION_KEY = "fuyu-screenshot-last-region";

export type LastRegion = { window: string; width: number; height: number; rect: PixelRect };

const whole = (value: unknown) => typeof value === "number" && Number.isInteger(value) && value >= 0;

export function lastRegionFor(saved: unknown, window: string, width: number, height: number): PixelRect | null {
  if (!saved || typeof saved !== "object") return null;
  const last = saved as Partial<LastRegion>;
  const rect = last.rect && typeof last.rect === "object" ? (last.rect as Partial<PixelRect>) : null;
  if (last.window !== window || last.width !== width || last.height !== height || !rect) return null;
  const { x, y, width: w, height: h } = rect;
  if (!whole(x) || !whole(y) || !whole(w) || !whole(h)) return null;
  if (w! < MIN_SELECTION || h! < MIN_SELECTION || x! + w! > width || y! + h! > height) return null;
  return { x: x!, y: y!, width: w!, height: h! };
}

export function loadLastRegion(window: string, width: number, height: number) {
  return lastRegionFor(readJson(LAST_REGION_KEY), window, width, height);
}

export function saveLastRegion(region: LastRegion) {
  writeJson(LAST_REGION_KEY, region);
}
