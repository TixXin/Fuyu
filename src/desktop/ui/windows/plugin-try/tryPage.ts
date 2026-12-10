import { isMacOS } from "../../lib/platform.ts";
import type { TryTheme } from "./api";

const TRY_BASE = `${isMacOS ? "fuyu-plugin://localhost" : "http://fuyu-plugin.localhost"}/try`;
const TRY_ID = /^[0-9a-f]{64}$/;
export const MIN_TRY_HEIGHT = 120;
export const MAX_TRY_HEIGHT = 1200;

export type TryQuery = { id: string | null; theme: TryTheme; title: string };

export function tryPageUrl(id: string, theme: TryTheme, locale: string): string {
  return `${TRY_BASE}/${id}/index.html#${new URLSearchParams({ theme, locale: locale === "en" ? "en" : "zh-CN" }).toString()}`;
}

export function readTryQuery(search: string): TryQuery {
  const params = new URLSearchParams(search);
  const id = params.get("id") ?? "";
  return {
    id: TRY_ID.test(id) ? id : null,
    theme: params.get("theme") === "light" ? "light" : "dark",
    title: params.get("title")?.trim().slice(0, 120) ?? "",
  };
}

export function tryFrameHeight(data: unknown): number | null {
  const size: unknown = (data as { fuyuTry?: { height?: unknown } } | null)?.fuyuTry?.height;
  if (typeof size !== "number" || !Number.isFinite(size)) return null;
  return Math.min(Math.max(Math.round(size), MIN_TRY_HEIGHT), MAX_TRY_HEIGHT);
}
