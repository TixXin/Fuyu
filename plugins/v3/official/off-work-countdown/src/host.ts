import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context, HttpFetch } from "@fuyu/plugin-base";
import { openOwnFile, storedObject } from "../../../../../packages/own-data-file/src/index.mjs";
import {
  HOLIDAY_RECHECK_MS,
  HOLIDAY_RETRY_DELAYS_MS,
  fetchYearHolidays,
  flattenHolidayCache,
  isYearCacheFresh,
  normalizeHolidayCache,
  targetHolidayYears,
  type HolidayCacheStore,
} from "./holidays.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import {
  DEFAULT_SETTINGS,
  METHODS,
  TOPICS,
  normalizeSettings,
  type HolidaySyncState,
  type OffWorkSettings,
  type OffWorkSnapshot,
} from "./model.ts";

export const name = "@fuyu/off-work-countdown";
export const inject = { clients: null, http: { required: false }, settings: { required: false } };

const CONFIG_FILE = "config.json";
const CACHE_FILE = "holidays-cache.json";

type HttpApi = { http?: { fetch?: HttpFetch } };

function resolveFetcher(ctx: Context): HttpFetch {
  return (input, init) => {
    const httpFetch = (ctx as unknown as HttpApi).http?.fetch;
    return httpFetch ? httpFetch(input, init) : fetch(input, init);
  };
}

function readJsonFile(file: string): unknown {
  if (!existsSync(file)) return null;
  try {
    return JSON.parse(readFileSync(file, "utf8")) as unknown;
  } catch {
    return null;
  }
}

let writeSeq = 0;

function writeJsonFileStrict(dir: string, file: string, data: unknown): void {
  mkdirSync(dir, { recursive: true });
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(data, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

function writeJsonFileQuietly(dir: string, file: string, data: unknown): void {
  try {
    writeJsonFileStrict(dir, file, data);
  } catch {
    void 0;
  }
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const fetcher = resolveFetcher(ctx);
  const cacheFile = join(ctx.dataDir, CACHE_FILE);

  const file = openOwnFile<OffWorkSettings>(join(ctx.dataDir, CONFIG_FILE), {
    parse: (raw) => normalizeSettings(storedObject(raw), DEFAULT_SETTINGS),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    later: (run, ms) => ctx.setTimeout(run, ms),
    back: ({ value }) => {
      if (value) saved = settings = value;
      publish();
      void syncHolidays(false);
    },
  });
  let settings: OffWorkSettings = file.load().value ?? normalizeSettings(null, DEFAULT_SETTINGS);
  let saved = settings;
  const holidayCache: HolidayCacheStore = normalizeHolidayCache(readJsonFile(cacheFile));
  let holidaySync: HolidaySyncState = {
    status: Object.keys(holidayCache).length > 0 ? "ready" : "idle",
    years: Object.keys(holidayCache).map(Number).sort((a, b) => a - b),
    source: Object.values(holidayCache)[0]?.source ?? null,
    updatedAt: Object.values(holidayCache).reduce<number | null>(
      (latest, entry) => (latest === null || entry.fetchedAt > latest ? entry.fetchedAt : latest),
      null,
    ),
    error: null,
  };

  let syncing = false;
  let retryIndex = 0;
  let cancelRetry: (() => void) | null = null;
  let disposed = false;
  const disposeController = new AbortController();

  (ctx as unknown as { effect: (run: () => () => void) => void }).effect(() => () => {
    file.flush();
    disposed = true;
    disposeController.abort();
    cancelRetry?.();
    cancelRetry = null;
  });

  function snapshot(): OffWorkSnapshot {
    return {
      settings,
      holidays: flattenHolidayCache(holidayCache),
      holidaySync,
      at: Date.now(),
    };
  }

  function publish(): OffWorkSnapshot {
    const next = snapshot();
    ctx.clients.publish(TOPICS.snapshot, next);
    return next;
  }

  function clearRetry(): void {
    cancelRetry?.();
    cancelRetry = null;
  }

  async function syncHolidays(force: boolean): Promise<OffWorkSnapshot> {
    if (disposed || !settings.useHolidays) return snapshot();
    if (syncing) return snapshot();
    const now = Date.now();
    const needed = targetHolidayYears(now).filter((year) => force || !isYearCacheFresh(holidayCache, year, now));
    if (needed.length === 0) return snapshot();

    clearRetry();
    syncing = true;
    holidaySync = { ...holidaySync, status: "loading", error: null };
    publish();

    const errors: string[] = [];
    let lastSource = holidaySync.source;
    let updated = false;
    try {
      for (const year of needed) {
        if (disposed) break;
        try {
          const data = await fetchYearHolidays(year, fetcher, undefined, Date.now(), disposeController.signal);
          holidayCache[String(year)] = data;
          lastSource = data.source;
          updated = true;
        } catch (error: unknown) {
          errors.push(error instanceof Error ? error.message : String(error));
        }
      }
      if (updated) {
        writeJsonFileQuietly(ctx.dataDir, cacheFile, holidayCache);
      }
      const years = Object.keys(holidayCache).map(Number).sort((a, b) => a - b);
      if (errors.length === 0) {
        retryIndex = 0;
        holidaySync = {
          status: years.length > 0 ? "ready" : "idle",
          years,
          source: lastSource,
          updatedAt: Date.now(),
          error: null,
        };
      } else {
        holidaySync = {
          status: "error",
          years,
          source: lastSource,
          updatedAt: updated ? Date.now() : holidaySync.updatedAt,
          error: errors[0],
        };
        const delay = HOLIDAY_RETRY_DELAYS_MS[retryIndex];
        if (!disposed && delay !== undefined) {
          retryIndex += 1;
          const stop = ctx.setTimeout(() => {
            cancelRetry = null;
            void syncHolidays(false);
          }, delay);
          cancelRetry = () => {
            if (typeof stop === "function") stop();
          };
        }
      }
    } finally {
      syncing = false;
    }
    return disposed ? snapshot() : publish();
  }

  ctx.clients.handle(METHODS.snapshot, () => snapshot());

  file.editing(ctx.clients)(METHODS.setSettings, async (params?: Partial<OffWorkSettings>) => {
    const prevHolidays = settings.useHolidays;
    const nextSettings = normalizeSettings(params, settings);
    settings = nextSettings;
    publish();
    if (!prevHolidays && settings.useHolidays) {
      retryIndex = 0;
      void syncHolidays(false);
    } else if (!settings.useHolidays) {
      clearRetry();
    }
    try {
      await file.saveSoon(nextSettings);
      saved = nextSettings;
    } catch (error) {
      settings = saved;
      publish();
      throw error;
    }
    return snapshot();
  });

  ctx.clients.handle(METHODS.refreshHolidays, () => {
    retryIndex = 0;
    return syncHolidays(true);
  });

  if (settings.useHolidays) {
    ctx.setTimeout(() => {
      void syncHolidays(false);
    }, 1_500);
  }
  ctx.setInterval(() => {
    retryIndex = 0;
    void syncHolidays(false);
  }, HOLIDAY_RECHECK_MS);
}
