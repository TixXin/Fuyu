export const MARKET_SOURCE = "market";

export type MarketFocusTarget = {
  query?: string;
  detail?: string;
  category?: string;
  bundle?: string;
};

export function parseMarketItemId(id: string): MarketFocusTarget | null {
  if (id === "home") return {};
  if (id.startsWith("category:")) {
    const category = id.slice("category:".length).trim();
    return category ? { category } : null;
  }
  if (id.startsWith("plugin:")) {
    const detail = id.slice("plugin:".length).trim();
    return detail ? { detail } : null;
  }
  return null;
}
