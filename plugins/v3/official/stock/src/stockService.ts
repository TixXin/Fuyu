import type { Context } from "@fuyu/plugin-base";
import {
  fuyuStockV1,
  type FuyuStockEntry,
  type FuyuStockQuote,
  type FuyuStockQuotesResult,
  type FuyuStockWatchlistResult,
} from "@fuyu/plugin-services";
import type { Quote, StockItem, StockState } from "./model.ts";

function toPublicStock(stock: StockItem): FuyuStockEntry {
  return {
    id: stock.id,
    code: stock.code,
    name: stock.name,
    kind: stock.kind,
  };
}

function toPublicQuote(quote: Quote | undefined): FuyuStockQuote | null {
  if (!quote) return null;
  return {
    id: quote.id,
    price: quote.price,
    change: quote.change,
    percent: quote.percent,
    time: quote.time,
    ...(quote.open !== undefined ? { open: quote.open } : {}),
    ...(quote.high !== undefined ? { high: quote.high } : {}),
    ...(quote.low !== undefined ? { low: quote.low } : {}),
    ...(quote.preClose !== undefined ? { preClose: quote.preClose } : {}),
  };
}

export function buildStockWatchlist(state: StockState): FuyuStockWatchlistResult {
  return {
    stocks: state.settings.stocks.map(toPublicStock),
    sample: state.settings.sample,
    colorScheme: state.settings.colorScheme,
    status: state.status,
    updatedAt: state.updatedAt,
    at: state.at,
  };
}

export function buildStockQuotes(state: StockState): FuyuStockQuotesResult {
  const stocks = state.settings.stocks.map((stock) => ({
    ...toPublicStock(stock),
    quote: toPublicQuote(state.quotes[stock.id]),
  }));
  return {
    ready: stocks.some((item) => item.quote !== null && item.quote.price !== null),
    stocks,
    sample: state.settings.sample,
    colorScheme: state.settings.colorScheme,
    status: state.status,
    source: state.source,
    updatedAt: state.updatedAt,
    at: state.at,
  };
}

export function registerStockService(
  ctx: Context,
  getState: () => StockState,
): { notifyChanged: (state: StockState) => void } {
  const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
  if (typeof services?.provide !== "function") {
    return { notifyChanged: () => {} };
  }
  const provider = services.provide(fuyuStockV1, {
    watchlist: () => buildStockWatchlist(getState()),
    quotes: () => buildStockQuotes(getState()),
  });
  return {
    notifyChanged(state) {
      try {
        provider.emit("changed", buildStockQuotes(state));
      } catch {
        return;
      }
    },
  };
}
