export type Market = "cn" | "hk" | "us" | "other";
export type ColorScheme = "redUp" | "greenUp";
export type BarMode = "rotate" | "fixed";
export type LayoutMode = "split" | "tiles" | "dual" | "table" | "cards";
export type SourceId = "eastmoney" | "tencent";

export interface StockItem {
  id: string;
  code: string;
  name: string;
  kind: string;
}

export interface StockSettings {
  stocks: StockItem[];
  sample: boolean;
  layout: LayoutMode;
  refreshSeconds: number;
  colorScheme: ColorScheme;
  showInBar: boolean;
  barMode: BarMode;
  barSeconds: number;
  barPrice: boolean;
  refreshOnOpen: boolean;
}

export interface Quote {
  id: string;
  price: number | null;
  change: number | null;
  percent: number | null;
  time: number | null;
  open?: number | null;
  high?: number | null;
  low?: number | null;
  preClose?: number | null;
}

export interface TrendSeries {
  id: string;
  preClose: number | null;
  points: number[];
  minutes: number[];
  span: number;
  volumes: number[];
  moves: VolumeMove[];
  updatedAt: number;
}

export type VolumeMove = -1 | 0 | 1;

export type FeedStatus = "idle" | "live" | "closed" | "holiday" | "offline";

export interface StockState {
  settings: StockSettings;
  quotes: Record<string, Quote>;
  trends?: Record<string, TrendSeries>;
  status: FeedStatus;
  source: SourceId | null;
  updatedAt: number | null;
  nextAt: number | null;
  loading: boolean;
  at: number;
}

export type AddResult = { ok: true; stock: StockItem } | { ok: false; reason: "invalid" | "duplicate" | "full" };

export const REFRESH_OPTIONS = [15, 30, 60, 120, 300] as const;
export const BAR_SECONDS_OPTIONS = [3, 5, 8, 10] as const;
export const LAYOUT_OPTIONS: readonly LayoutMode[] = ["split", "tiles", "dual", "table", "cards"] as const;
export const MAX_STOCKS = 20;
export const SOFT_REFRESH_MS = 10_000;
export const VOLUME_BAR_MINUTES = 5;

export function sampleStocks(zh: boolean): StockItem[] {
  if (zh) {
    return [
      { id: "1.000001", code: "000001", name: "上证指数", kind: "指数" },
      { id: "1.600519", code: "600519", name: "贵州茅台", kind: "沪A" },
      { id: "116.00700", code: "00700", name: "腾讯控股", kind: "港股" },
      { id: "105.AAPL", code: "AAPL", name: "苹果", kind: "美股" },
      { id: "105.NVDA", code: "NVDA", name: "英伟达", kind: "美股" },
      { id: "0.300750", code: "300750", name: "宁德时代", kind: "深A" },
    ];
  }
  return [
    { id: "1.000001", code: "000001", name: "SSE Composite", kind: "Index" },
    { id: "1.600519", code: "600519", name: "Kweichow Moutai", kind: "SSE" },
    { id: "116.00700", code: "00700", name: "Tencent", kind: "HK" },
    { id: "105.AAPL", code: "AAPL", name: "Apple", kind: "US" },
    { id: "105.NVDA", code: "NVDA", name: "NVIDIA", kind: "US" },
    { id: "0.300750", code: "300750", name: "CATL", kind: "SZSE" },
  ];
}

export const SAMPLE_STOCKS: readonly StockItem[] = sampleStocks(true);

export const DEFAULT_SETTINGS: StockSettings = {
  stocks: [],
  sample: false,
  layout: "split",
  refreshSeconds: 30,
  colorScheme: "redUp",
  showInBar: true,
  barMode: "rotate",
  barSeconds: 5,
  barPrice: false,
  refreshOnOpen: true,
};

export const METHODS = {
  getState: "getState",
  setSettings: "setSettings",
  search: "search",
  addStock: "addStock",
  removeStock: "removeStock",
  moveStock: "moveStock",
  restoreSample: "restoreSample",
  refresh: "refresh",
  getTrend: "getTrend",
} as const;

export const TOPICS = { state: "state" } as const;

const QUOTE_ID = /^\d{1,3}\.[A-Za-z0-9_.-]{1,16}$/;

export function marketOf(id: string): Market {
  const prefix = id.slice(0, id.indexOf("."));
  if (prefix === "0" || prefix === "1") return "cn";
  if (prefix === "116" || prefix === "124" || prefix === "128") return "hk";
  if (prefix === "105" || prefix === "106" || prefix === "107") return "us";
  return "other";
}

export function isQuoteId(value: unknown): value is string {
  return typeof value === "string" && QUOTE_ID.test(value);
}

function clip(value: unknown, max: number): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

export function normalizeStock(raw: unknown): StockItem | null {
  if (!raw || typeof raw !== "object") return null;
  const src = raw as Record<string, unknown>;
  if (!isQuoteId(src.id)) return null;
  const code = clip(src.code, 16) || src.id.slice(src.id.indexOf(".") + 1);
  return { id: src.id, code, name: clip(src.name, 32) || code, kind: clip(src.kind, 16) };
}

function pick<T>(value: unknown, allowed: readonly T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export function normalizeSettings(raw: unknown, base: StockSettings = DEFAULT_SETTINGS): StockSettings {
  const src = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  let stocks = base.stocks;
  if (Array.isArray(src.stocks)) {
    const seen = new Set<string>();
    stocks = [];
    for (const item of src.stocks) {
      const stock = normalizeStock(item);
      if (!stock || seen.has(stock.id) || stocks.length >= MAX_STOCKS) continue;
      seen.add(stock.id);
      stocks.push(stock);
    }
  }
  return {
    stocks,
    sample: stocks.length > 0 && flag(src.sample, base.sample),
    layout: pick(src.layout, LAYOUT_OPTIONS, base.layout),
    refreshSeconds: pick(src.refreshSeconds, REFRESH_OPTIONS, base.refreshSeconds as (typeof REFRESH_OPTIONS)[number]),
    colorScheme: pick(src.colorScheme, ["redUp", "greenUp"] as const, base.colorScheme),
    showInBar: flag(src.showInBar, base.showInBar),
    barMode: pick(src.barMode, ["rotate", "fixed"] as const, base.barMode),
    barSeconds: pick(src.barSeconds, BAR_SECONDS_OPTIONS, base.barSeconds as (typeof BAR_SECONDS_OPTIONS)[number]),
    barPrice: flag(src.barPrice, base.barPrice),
    refreshOnOpen: flag(src.refreshOnOpen, base.refreshOnOpen),
  };
}

export function initialSettings(raw: unknown, zh = true): StockSettings {
  if (raw && typeof raw === "object" && Array.isArray((raw as Record<string, unknown>).stocks)) {
    return normalizeSettings(raw);
  }
  const base = normalizeSettings(raw);
  return { ...base, stocks: sampleStocks(zh), sample: true };
}

export function marketBadge(stock: StockItem): string {
  const market = marketOf(stock.id);
  if (market === "cn") return cnExchange(stock.id).toUpperCase();
  if (market === "hk") return "HK";
  if (market === "us") return "US";
  return stock.kind.slice(0, 4).toUpperCase() || "MKT";
}

export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  if (from < 0 || from >= next.length || to < 0 || to >= next.length || from === to) return next;
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

export type Trend = "up" | "down" | "flat" | "none";

export function trendOf(quote: Quote | undefined): Trend {
  if (!quote || quote.price === null || quote.change === null) return "none";
  if (quote.change > 0) return "up";
  if (quote.change < 0) return "down";
  return "flat";
}

export function decimalsFor(price: number): number {
  return price >= 1 ? 2 : 3;
}

export function formatPrice(value: number | null): string {
  if (value === null || !Number.isFinite(value)) return "--";
  return value.toFixed(decimalsFor(Math.abs(value)));
}

export function formatPercent(value: number | null): string {
  if (value === null || !Number.isFinite(value)) return "--";
  const sign = value > 0 ? "+" : value < 0 ? "−" : "";
  return `${sign}${Math.abs(value).toFixed(2)}%`;
}

export function formatChange(value: number | null, price: number | null): string {
  if (value === null || !Number.isFinite(value)) return "--";
  const sign = value > 0 ? "+" : value < 0 ? "−" : "";
  return `${sign}${Math.abs(value).toFixed(decimalsFor(Math.abs(price ?? value)))}`;
}

function shortCount(value: number): string {
  return value.toFixed(value >= 100 ? 0 : value >= 10 ? 1 : 2);
}

export function formatCount(value: number, zh: boolean): string {
  const steps: readonly (readonly [number, string])[] = zh
    ? [[1e8, "亿"], [1e4, "万"]]
    : [[1e9, "B"], [1e6, "M"], [1e3, "K"]];
  for (const [size, unit] of steps) if (value >= size) return `${shortCount(value / size)}${unit}`;
  return String(Math.round(value));
}

export function tradedVolume(series: TrendSeries | undefined): number {
  return series ? series.volumes.reduce((total, volume) => total + volume, 0) : 0;
}

export function volumeBarIndex(minute: number, count: number): number {
  return Math.min(count - 1, Math.max(0, Math.ceil(minute / VOLUME_BAR_MINUTES) - 1));
}

export function cnExchange(id: string): "sh" | "sz" | "bj" {
  if (id.startsWith("1.")) return "sh";
  const code = id.slice(2);
  return /^(8|4|92)/.test(code) ? "bj" : "sz";
}

export function displayCode(stock: StockItem): string {
  const market = marketOf(stock.id);
  if (market === "cn") return `${cnExchange(stock.id).toUpperCase()}${stock.code}`;
  if (market === "hk") return `HK${stock.code}`;
  return stock.code.replace(/_/g, ".");
}
