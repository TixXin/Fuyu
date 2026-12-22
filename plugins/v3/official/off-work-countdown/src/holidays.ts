import type { HttpFetch } from "@fuyu/plugin-base";
import type { HolidayDay, HolidayYearData } from "./model.ts";

export const HOLIDAY_CACHE_TTL_MS = 30 * 86_400_000;
export const HOLIDAY_EMPTY_TTL_MS = 86_400_000;
export const HOLIDAY_RECHECK_MS = 6 * 3_600_000;
export const HOLIDAY_RETRY_DELAYS_MS = [15_000, 60_000, 300_000] as const;
const FETCH_TIMEOUT_MS = 8_000;
const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

export interface HolidayMirror {
  id: string;
  url: (year: number) => string;
}

export const HOLIDAY_MIRRORS: readonly HolidayMirror[] = [
  { id: "jsdelivr", url: (year) => `https://cdn.jsdelivr.net/gh/NateScarlet/holiday-cn@master/${year}.json` },
  { id: "fastly", url: (year) => `https://fastly.jsdelivr.net/gh/NateScarlet/holiday-cn@master/${year}.json` },
  { id: "github", url: (year) => `https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/${year}.json` },
];

export type HolidayCacheStore = Record<string, HolidayYearData>;

export function parseHolidayCnPayload(raw: unknown, expectedYear: number): HolidayDay[] | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as { year?: unknown; days?: unknown };
  if (obj.year !== undefined && Number(obj.year) !== expectedYear) return null;
  if (!Array.isArray(obj.days)) return null;
  const days: HolidayDay[] = [];
  for (const item of obj.days) {
    if (!item || typeof item !== "object") continue;
    const entry = item as { date?: unknown; name?: unknown; isOffDay?: unknown };
    if (typeof entry.date !== "string" || !DATE_RE.test(entry.date)) continue;
    if (typeof entry.isOffDay !== "boolean") continue;
    const name = typeof entry.name === "string" ? entry.name.trim() : "";
    days.push({ date: entry.date, name, isOffDay: entry.isOffDay });
  }
  return days;
}

export function normalizeHolidayCache(raw: unknown): HolidayCacheStore {
  if (!raw || typeof raw !== "object") return {};
  const result: HolidayCacheStore = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    const year = Number(key);
    if (!Number.isInteger(year) || year < 2000 || year > 2100) continue;
    if (!value || typeof value !== "object") continue;
    const entry = value as { days?: unknown; source?: unknown; fetchedAt?: unknown };
    const days = parseHolidayCnPayload({ year, days: entry.days }, year);
    if (!days) continue;
    result[String(year)] = {
      year,
      days,
      source: typeof entry.source === "string" && entry.source ? entry.source : "cache",
      fetchedAt: typeof entry.fetchedAt === "number" && Number.isFinite(entry.fetchedAt) ? entry.fetchedAt : 0,
    };
  }
  return result;
}

export function flattenHolidayCache(store: HolidayCacheStore): Record<string, HolidayDay> {
  const map: Record<string, HolidayDay> = {};
  for (const yearData of Object.values(store)) {
    for (const day of yearData.days) {
      map[day.date] = day;
    }
  }
  return map;
}

export function targetHolidayYears(at: number): number[] {
  const dt = new Date(at);
  const year = dt.getFullYear();
  return dt.getMonth() >= 10 ? [year, year + 1] : [year];
}

export function isYearCacheFresh(store: HolidayCacheStore, year: number, now: number): boolean {
  const entry = store[String(year)];
  if (!entry) return false;
  return now - entry.fetchedAt < (entry.days.length > 0 ? HOLIDAY_CACHE_TTL_MS : HOLIDAY_EMPTY_TTL_MS);
}

export async function fetchYearHolidays(
  year: number,
  fetcher: HttpFetch,
  mirrors: readonly HolidayMirror[] = HOLIDAY_MIRRORS,
  now = Date.now(),
  abortSignal?: AbortSignal,
): Promise<HolidayYearData> {
  const errors: string[] = [];
  for (const mirror of mirrors) {
    if (abortSignal?.aborted) throw new Error("aborted");
    try {
      const timeout = AbortSignal.timeout(FETCH_TIMEOUT_MS);
      const signal = abortSignal ? AbortSignal.any([abortSignal, timeout]) : timeout;
      const response = await fetcher(mirror.url(year), {
        signal,
        headers: { accept: "application/json" },
      });
      if (!response.ok) {
        errors.push(`${mirror.id}: HTTP ${response.status}`);
        continue;
      }
      const json: unknown = await response.json();
      const days = parseHolidayCnPayload(json, year);
      if (!days) {
        errors.push(`${mirror.id}: invalid payload`);
        continue;
      }
      return { year, days, source: mirror.id, fetchedAt: now };
    } catch (error: unknown) {
      if (abortSignal?.aborted) throw error;
      const msg = error instanceof Error ? error.message : String(error);
      errors.push(`${mirror.id}: ${msg}`);
    }
  }
  throw new Error(errors.join("; ") || `Failed to fetch holidays for ${year}`);
}
