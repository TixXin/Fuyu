import type { ServiceDefinition } from "../define.mjs";

export type FuyuStockColorScheme = "redUp" | "greenUp";
export type FuyuStockFeedStatus = "idle" | "live" | "closed" | "holiday" | "offline";
export type FuyuStockSource = "eastmoney" | "tencent";

export type FuyuStockEntry = {
  id: string;
  code: string;
  name: string;
  kind: string;
};

export type FuyuStockQuote = {
  id: string;
  price: number | null;
  change: number | null;
  percent: number | null;
  time: number | null;
  open?: number | null;
  high?: number | null;
  low?: number | null;
  preClose?: number | null;
};

export type FuyuStockQuoteEntry = FuyuStockEntry & {
  quote: FuyuStockQuote | null;
};

export type FuyuStockWatchlistResult = {
  stocks: FuyuStockEntry[];
  sample: boolean;
  colorScheme: FuyuStockColorScheme;
  status: FuyuStockFeedStatus;
  updatedAt: number | null;
  at: number;
};

export type FuyuStockQuotesResult = {
  ready: boolean;
  stocks: FuyuStockQuoteEntry[];
  sample: boolean;
  colorScheme: FuyuStockColorScheme;
  status: FuyuStockFeedStatus;
  source: FuyuStockSource | null;
  updatedAt: number | null;
  at: number;
};

export type FuyuStockMethods = {
  /** Returns the configured stock watchlist metadata and color scheme from @fuyu/stock. */
  watchlist(): FuyuStockWatchlistResult;
  /** Returns the configured stock watchlist merged with latest cached/live quotes from @fuyu/stock. */
  quotes(): FuyuStockQuotesResult;
};

export type FuyuStockEvents = {
  /** Fired whenever the watchlist or fetched stock quotes update. */
  changed: FuyuStockQuotesResult;
};

/** @since 0.3.17-beta.3 */
export declare const fuyuStockV1: ServiceDefinition<FuyuStockMethods, FuyuStockEvents, Record<never, never>>;
