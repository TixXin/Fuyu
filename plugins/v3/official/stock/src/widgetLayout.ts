import { trendOf, type Quote, type StockItem } from "./model.ts";

export type WidgetMode = "compact" | "wide" | "strip" | "list";

export interface WidgetPlan {
  mode: WidgetMode;
  sideRows: number;
  stripCards: number;
  listRows: number;
  showSpark: boolean;
  showCode: boolean;
}

export interface WatchlistTally {
  up: number;
  down: number;
}

export function widgetPlan(width: number, height: number, stockCount: number): WidgetPlan {
  const safeW = Number.isFinite(width) && width > 0 ? width : 112;
  const safeH = Number.isFinite(height) && height > 0 ? height : 112;
  const tall = safeH >= 180;
  const mode: WidgetMode = tall ? "list" : safeW >= 340 ? "strip" : safeW >= 190 ? "wide" : "compact";
  const others = Math.max(0, stockCount - 1);
  const sideRows = mode === "wide" ? Math.min(others, safeH >= 112 ? 3 : 2) : 0;
  const stripCards = mode === "strip" ? Math.min(others, Math.max(1, Math.min(4, Math.floor((safeW - 188) / 90)))) : 0;
  const listRows = mode === "list" ? Math.min(stockCount, Math.max(3, Math.floor((safeH - 34) / 31))) : 0;
  return {
    mode,
    sideRows,
    stripCards,
    listRows,
    showSpark: (mode === "list" && safeW >= 240) || (mode === "wide" && others === 0) || mode === "strip",
    showCode: safeW >= 220,
  };
}

export function tallyQuotes(stocks: readonly StockItem[], quotes: Readonly<Record<string, Quote>>): WatchlistTally {
  let up = 0;
  let down = 0;
  for (const stock of stocks) {
    const trend = trendOf(quotes[stock.id]);
    if (trend === "up") up += 1;
    else if (trend === "down") down += 1;
  }
  return { up, down };
}
