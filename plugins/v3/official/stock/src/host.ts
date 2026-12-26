import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context, PluginSetupState } from "@fuyu/plugin-base";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { bindLocale, currentLocale } from "./locale.ts";
import { isSessionTime, looksLikeHoliday, nextOpenAt, watchedMarkets } from "./market.ts";
import {
  MAX_STOCKS,
  METHODS,
  SOFT_REFRESH_MS,
  TOPICS,
  initialSettings,
  isQuoteId,
  marketOf,
  moveItem,
  normalizeSettings,
  normalizeStock,
  sampleStocks,
  type AddResult,
  type FeedStatus,
  type Market,
  type Quote,
  type SourceId,
  type StockSettings,
  type StockState,
  type TrendSeries,
} from "./model.ts";
import { fetchQuotes, fetchTrend, searchStocks, type HttpFetch } from "./sources.ts";
import { registerStockService } from "./stockService.ts";
import { SETUP_HINT } from "./text.ts";

export const name = "@fuyu/stock";
export const inject = { clients: null, commands: null, http: { required: false }, settings: { required: false } };

const CONFIG_FILE = "config.json";
const CACHE_FILE = "cache.json";
const BACKOFF_SECONDS = [60, 120, 300, 600];
const HOLIDAY_RECHECK_MS = 30 * 60_000;
const MAX_SLEEP_MS = 6 * 60 * 60_000;
const TREND_TTL_MS = 2 * 60_000;
const PREFETCH_TRENDS = 8;

type SetupApi = { settings?: { setup?: (state: PluginSetupState) => Promise<void> | void } };
type HttpApi = { http?: { fetch?: HttpFetch } };

function readJson(file: string): unknown {
  try {
    return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null;
  } catch {
    return null;
  }
}

let writeSeq = 0;

function writeJsonStrict(dir: string, file: string, value: unknown): void {
  mkdirSync(dir, { recursive: true });
  const target = join(dir, file);
  const temp = `${target}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(value, null, 2)}\n`, "utf8");
    renameSync(temp, target);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

function writeJsonQuietly(dir: string, file: string, value: unknown): void {
  try {
    writeJsonStrict(dir, file, value);
  } catch {
    void 0;
  }
}

function loadCache(raw: unknown): Map<string, Quote> {
  const quotes = new Map<string, Quote>();
  const list = raw && typeof raw === "object" ? (raw as { quotes?: unknown }).quotes : null;
  if (!Array.isArray(list)) return quotes;
  for (const item of list) {
    if (!item || typeof item !== "object" || !isQuoteId((item as Quote).id)) continue;
    const quote = item as Quote;
    const n = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? value : null);
    quotes.set(quote.id, { id: quote.id, price: n(quote.price), change: n(quote.change), percent: n(quote.percent), time: n(quote.time) });
  }
  return quotes;
}

function reportSetup(ctx: Context, state: PluginSetupState): void {
  try {
    void Promise.resolve((ctx as unknown as SetupApi).settings?.setup?.(state)).catch(() => {});
  } catch {
    return;
  }
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const fetcher: HttpFetch = (input, init) => {
    const httpFetch = (ctx as unknown as HttpApi).http?.fetch;
    return httpFetch ? httpFetch(input, init) : fetch(input, init);
  };

  const zh = () => currentLocale() === "zh-CN";
  const settingsOf = ({ value, fresh }: LoadedFile<StockSettings>) => value ?? (fresh ? initialSettings(null, zh()) : normalizeSettings({ stocks: [] }));
  const file = openOwnFile<StockSettings>(join(ctx.dataDir, CONFIG_FILE), {
    parse: (raw) => initialSettings(storedObject(raw, "stocks"), zh()),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => {
      settings = settingsOf(loaded);
      reportStocks();
      publish();
      void refresh();
    },
  });
  const edit = file.editing(ctx.clients);
  let settings: StockSettings = settingsOf(file.load());
  const quotes = loadCache(readJson(join(ctx.dataDir, CACHE_FILE)));
  const trends = new Map<string, TrendSeries>();
  const pendingTrends = new Map<string, Promise<TrendSeries | null>>();
  let source: SourceId | null = null;
  let updatedAt: number | null = null;
  let failures = 0;
  let loading = false;
  let nextAt: number | null = null;
  let running: Promise<StockState> | null = null;
  let stopTimer: (() => Promise<void>) | null = null;
  let disposed = false;
  (ctx as unknown as { on?: (event: string, fn: () => void) => void }).on?.("dispose", () => {
    disposed = true;
  });

  const quotesOf = (market: Market) => settings.stocks.filter((stock) => marketOf(stock.id) === market).map((stock) => quotes.get(stock.id));

  function feed(at: number): { status: FeedStatus; delay: number | null } {
    if (settings.stocks.length === 0) return { status: "idle", delay: null };
    const markets = watchedMarkets(settings.stocks);
    const inSession = [...markets].filter((market) => market !== "other" && isSessionTime(market, at));
    const active =
      inSession.some((market) => !looksLikeHoliday(market, at, quotesOf(market))) ||
      (markets.has("other") && (["cn", "hk", "us"] as const).some((market) => isSessionTime(market, at)));
    const retry = failures > 0 ? BACKOFF_SECONDS[Math.min(failures, BACKOFF_SECONDS.length) - 1] * 1000 : null;
    if (retry !== null && (active || quotes.size === 0)) return { status: "offline", delay: retry };
    if (active) return { status: "live", delay: settings.refreshSeconds * 1000 };
    if (inSession.length > 0) return { status: "holiday", delay: retry ?? HOLIDAY_RECHECK_MS };
    const open = nextOpenAt(markets, at);
    const delay = open === null ? MAX_SLEEP_MS : Math.min(MAX_SLEEP_MS, Math.max(60_000, open - at + 5_000));
    return { status: "closed", delay: retry ?? delay };
  }

  const snapshot = (): StockState => {
    const at = Date.now();
    const shown: Record<string, Quote> = {};
    const shownTrends: Record<string, TrendSeries> = {};
    for (const stock of settings.stocks) {
      const quote = quotes.get(stock.id);
      if (quote) shown[stock.id] = quote;
      const series = trends.get(stock.id);
      if (series) shownTrends[stock.id] = series;
    }
    return { settings, quotes: shown, trends: shownTrends, status: feed(at).status, source, updatedAt, nextAt, loading, at };
  };

  const stockService = registerStockService(ctx, snapshot);

  const publish = () => {
    if (disposed) return;
    const state = snapshot();
    try {
      ctx.clients.publish(TOPICS.state, state);
      stockService.notifyChanged(state);
    } catch {
      return;
    }
  };

  const reportStocks = () => reportSetup(ctx, { needed: settings.stocks.length === 0, hint: SETUP_HINT });

  const persist = (nextSettings: StockSettings) => {
    file.save(nextSettings);
    settings = nextSettings;
    reportStocks();
  };

  function schedule() {
    if (stopTimer) {
      void stopTimer();
      stopTimer = null;
    }
    nextAt = null;
    if (disposed) return;
    const { delay } = feed(Date.now());
    if (delay === null) return;
    nextAt = Date.now() + delay;
    try {
      stopTimer = ctx.setTimeout(() => {
        stopTimer = null;
        void refresh();
      }, delay);
    } catch {
      stopTimer = null;
    }
  }

  function ensureTrend(id: string, force = false): Promise<TrendSeries | null> {
    if (!isQuoteId(id)) return Promise.resolve(null);
    const existing = trends.get(id);
    if (!force && existing && Date.now() - existing.updatedAt < TREND_TTL_MS) {
      return Promise.resolve(existing);
    }
    const inflight = pendingTrends.get(id);
    if (inflight) return inflight;
    const task = fetchTrend(fetcher, id)
      .then((series) => {
        if (series && !disposed) {
          trends.set(id, series);
          publish();
        }
        return series;
      })
      .finally(() => {
        pendingTrends.delete(id);
      });
    pendingTrends.set(id, task);
    return task;
  }

  function prefetchTrends(ids: readonly string[]) {
    for (const id of ids.slice(0, PREFETCH_TRENDS)) {
      void ensureTrend(id, false);
    }
  }

  async function runRefresh(): Promise<StockState> {
    const ids = settings.stocks.map((stock) => stock.id);
    if (ids.length === 0) {
      schedule();
      publish();
      return snapshot();
    }
    loading = true;
    publish();
    try {
      const result = await fetchQuotes(fetcher, ids);
      for (const quote of result.quotes) quotes.set(quote.id, quote);
      for (const id of [...quotes.keys()]) if (!ids.includes(id)) quotes.delete(id);
      for (const id of [...trends.keys()]) if (!ids.includes(id)) trends.delete(id);
      source = result.source;
      updatedAt = Date.now();
      failures = 0;
      writeJsonQuietly(ctx.dataDir, CACHE_FILE, { quotes: [...quotes.values()] });
      prefetchTrends(ids);
    } catch {
      failures += 1;
    } finally {
      loading = false;
    }
    schedule();
    publish();
    return snapshot();
  }

  function refresh(soft = false): Promise<StockState> {
    if (running) return running;
    if (soft && updatedAt !== null && Date.now() - updatedAt < SOFT_REFRESH_MS) return Promise.resolve(snapshot());
    const asked = new Set(settings.stocks.map((stock) => stock.id));
    running = runRefresh().finally(() => {
      running = null;
      if (!disposed && settings.stocks.some((stock) => !asked.has(stock.id))) void refresh();
    });
    return running;
  }

  reportStocks();
  void refresh();

  ctx.clients.handle(METHODS.getState, async () => snapshot());

  edit(METHODS.setSettings, async (params?: unknown) => {
    const patch = params && typeof params === "object" ? { ...(params as Record<string, unknown>) } : {};
    delete patch.stocks;
    const before = settings.refreshSeconds;
    persist(normalizeSettings({ ...settings, ...patch }, settings));
    if (settings.refreshSeconds !== before) schedule();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.search, async (params?: { keyword?: unknown }) => {
    const keyword = typeof params?.keyword === "string" ? params.keyword : "";
    return searchStocks(fetcher, keyword);
  });

  edit(METHODS.addStock, async (params?: { stock?: unknown }): Promise<AddResult> => {
    const stock = normalizeStock(params?.stock);
    if (!stock) return { ok: false, reason: "invalid" };
    if (settings.stocks.some((item) => item.id === stock.id)) return { ok: false, reason: "duplicate" };
    if (settings.stocks.length >= MAX_STOCKS) return { ok: false, reason: "full" };
    persist({ ...settings, stocks: [...settings.stocks, stock], sample: false });
    void refresh();
    return { ok: true, stock };
  });

  edit(METHODS.removeStock, async (params?: { id?: unknown }) => {
    persist({ ...settings, stocks: settings.stocks.filter((stock) => stock.id !== params?.id), sample: false });
    quotes.delete(String(params?.id));
    schedule();
    publish();
    return snapshot();
  });

  edit(METHODS.moveStock, async (params?: { from?: unknown; to?: unknown }) => {
    const from = Number(params?.from);
    const to = Number(params?.to);
    if (Number.isInteger(from) && Number.isInteger(to)) {
      persist({ ...settings, stocks: moveItem(settings.stocks, from, to), sample: false });
      publish();
    }
    return snapshot();
  });

  edit(METHODS.restoreSample, async () => {
    if (settings.stocks.length > 0 && !settings.sample) return snapshot();
    persist({ ...settings, stocks: sampleStocks(zh()), sample: true });
    return refresh();
  }, { whole: true });

  ctx.clients.handle(METHODS.refresh, async (params?: { soft?: unknown }) => refresh(params?.soft === true));

  ctx.clients.handle(METHODS.getTrend, async (params?: { id?: unknown; force?: unknown }) => {
    const id = typeof params?.id === "string" ? params.id : "";
    await ensureTrend(id, params?.force === true);
    return snapshot();
  });

  ctx.commands.register("refresh", () => refresh(), {
    title: { "zh-CN": "立即刷新行情", en: "Refresh quotes now" },
  });
}
