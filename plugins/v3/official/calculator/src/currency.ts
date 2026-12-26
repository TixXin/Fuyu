import type { Context, HttpFetch } from "@fuyu/plugin-base";

export const CURRENCIES = [
  "CNY", "USD", "EUR", "JPY", "HKD", "GBP", "KRW", "TWD", "MOP", "SGD", "AUD", "CAD", "CHF", "NZD", "THB", "MYR",
  "RUB", "INR", "VND", "PHP", "IDR", "AED", "SAR", "SEK", "NOK", "DKK", "BRL", "MXN", "ZAR", "TRY",
] as const;

export const DEFAULT_FROM = "CNY";
export const RATES_URL = "https://open.er-api.com/v6/latest/USD";
export const FALLBACK_RATES_URL = "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.json";

const REQUEST_TIMEOUT_MS = 10_000;

export type ParsedRates = { rates: Record<string, number>; updatedAt: number };

export function convertCurrency(rates: Record<string, number>, value: number, from: string, to: string): number | null {
  const source = rates[from];
  const target = rates[to];
  if (!(source > 0) || !(target > 0)) return null;
  return (value / source) * target;
}

export function parseRatesResponse(data: unknown): ParsedRates | null {
  if (!data || typeof data !== "object") return null;
  const body = data as { result?: unknown; rates?: unknown; time_last_update_unix?: unknown };
  if (body.result !== "success" || !body.rates || typeof body.rates !== "object") return null;
  const rates: Record<string, number> = {};
  for (const [code, value] of Object.entries(body.rates as Record<string, unknown>)) {
    if (/^[A-Z]{3}$/.test(code) && typeof value === "number" && value > 0 && Number.isFinite(value)) rates[code] = value;
  }
  if (!rates.USD) return null;
  const updatedAt = typeof body.time_last_update_unix === "number" ? body.time_last_update_unix * 1000 : Date.now();
  return { rates, updatedAt };
}

export function parseCurrencyApiResponse(data: unknown): ParsedRates | null {
  if (!data || typeof data !== "object") return null;
  const body = data as { date?: unknown; usd?: unknown };
  if (!body.usd || typeof body.usd !== "object") return null;
  const rates: Record<string, number> = {};
  for (const [rawCode, value] of Object.entries(body.usd as Record<string, unknown>)) {
    const code = rawCode.toUpperCase();
    if (/^[A-Z]{3}$/.test(code) && typeof value === "number" && value > 0 && Number.isFinite(value)) rates[code] = value;
  }
  if (!rates.USD) return null;
  const parsedDate = typeof body.date === "string" && /^\d{4}-\d{2}-\d{2}$/.test(body.date) ? Date.parse(`${body.date}T00:00:00Z`) : Number.NaN;
  return { rates, updatedAt: Number.isFinite(parsedDate) ? parsedDate : Date.now() };
}

type FetchLike = (url: string, init?: { headers?: Record<string, string>; signal?: AbortSignal }) => Promise<{ ok: boolean; status: number; json: () => Promise<unknown> }>;

type HttpApi = { http?: { fetch?: HttpFetch } };

export function resolveFetcher(ctx: Context): HttpFetch {
  return (input, init) => {
    const httpFetch = (ctx as unknown as HttpApi).http?.fetch;
    return httpFetch ? httpFetch(input, init) : fetch(input, init);
  };
}

async function downloadRates(url: string, parse: (data: unknown) => ParsedRates | null, fetcher: FetchLike): Promise<ParsedRates> {
  const signal = AbortSignal.timeout(REQUEST_TIMEOUT_MS);
  const late = new Promise<never>((_resolve, reject) => {
    signal.onabort = () => reject(signal.reason);
  });
  const response = await Promise.race([fetcher(url, { headers: { Accept: "application/json" }, signal }), late]);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const parsed = parse(await response.json());
  if (!parsed) throw new Error("bad response");
  return parsed;
}

export async function fetchLatestRates(fetcher: FetchLike): Promise<ParsedRates> {
  try {
    return await downloadRates(RATES_URL, parseRatesResponse, fetcher);
  } catch (primaryError) {
    try {
      return await downloadRates(FALLBACK_RATES_URL, parseCurrencyApiResponse, fetcher);
    } catch {
      throw primaryError;
    }
  }
}
