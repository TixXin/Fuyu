import { readString, writeString } from "../../lib/storage.ts";

export const SHELF_LAYOUT_KEY = "fuyu-file-shelf-layout";

export const SHELF_LAYOUTS = ["list", "grid"] as const;

export type ShelfLayout = (typeof SHELF_LAYOUTS)[number];

export function normalizeShelfLayout(value: unknown): ShelfLayout {
  return value === "grid" ? "grid" : "list";
}

export function loadShelfLayout(): ShelfLayout {
  return normalizeShelfLayout(readString(SHELF_LAYOUT_KEY));
}

export function saveShelfLayout(layout: ShelfLayout): boolean {
  return writeString(SHELF_LAYOUT_KEY, layout);
}
