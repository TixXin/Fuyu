import { convertCurrency } from "./currency.ts";
import { tryEvaluate } from "./expr.ts";
import { formatAmount, formatPlain, isPlainNumber } from "./format.ts";
import type { Locale } from "./locale.ts";
import { UNIT_NAMES } from "./names.ts";
import { parseQuery, type Target } from "./query.ts";
import { convertUnit } from "./units.ts";

export const SEARCH_SOURCE_ID = "@fuyu/calculator";

export interface CalculatorSearchItem {
  id: string;
  title: string;
  subtitle: string;
  icon: "calculator";
  score: number;
  copy: string;
}

export interface CalculatorSearchSource {
  id: string;
  label: { "zh-CN": string; en: string };
  icon: "calculator";
  order: number;
  timeoutMs: number;
  search(query: { text: string; locale?: Locale; id?: string }): CalculatorSearchItem[] | Promise<CalculatorSearchItem[]>;
}

export interface SearchSourcesApi {
  register(spec: CalculatorSearchSource): () => void;
}

export interface CalculatorEnv {
  digits: () => number;
  rates: () => Record<string, number>;
  wantRates: () => unknown;
}

const SUBTITLE = {
  calc: { "zh-CN": "计算结果 · 回车复制", en: "Result · Enter to copy" },
  unit: { "zh-CN": "单位换算 · 回车复制", en: "Unit conversion · Enter to copy" },
  currency: { "zh-CN": "汇率换算 · 回车复制", en: "Currency · Enter to copy" },
};
const PINNED = /^(?:calc|unit|currency):(.+)$/s;
const OPERATOR = /[+\-*/^%×÷()!√]|\b(?:sqrt|sin|cos|tan|log|ln|abs|pi|mod)\b/i;

export function searchSourcesApi(ctx: unknown): SearchSourcesApi | null {
  try {
    const api = (ctx as { searchSources?: unknown }).searchSources;
    return api && typeof api === "object" && typeof (api as SearchSourcesApi).register === "function" ? (api as SearchSourcesApi) : null;
  } catch {
    return null;
  }
}

export function withSearchSources(ctx: unknown, use: (api: SearchSourcesApi) => void): void {
  const inject = (ctx as { inject?: unknown }).inject;
  if (typeof inject !== "function") return;
  inject.call(ctx, ["search.sources"], (inner: unknown) => {
    const api = searchSourcesApi(inner);
    if (api) use(api);
  });
}

function targetName(target: Target, locale: Locale): string {
  if (target.kind === "currency") return target.code;
  const pair = UNIT_NAMES[`${target.category}:${target.id}`];
  return pair ? pair[locale === "en" ? 1 : 0] : target.id;
}

function item(text: string, shown: string, copy: string, kind: keyof typeof SUBTITLE, locale: Locale): CalculatorSearchItem {
  return { id: `${kind}:${text}`, title: `${text} = ${shown}`, subtitle: SUBTITLE[kind][locale], icon: "calculator", score: 1, copy };
}

export function calculate(raw: string, locale: Locale, env: CalculatorEnv): CalculatorSearchItem[] {
  const text = raw.trim();
  if (!text || !/\d/.test(text) || isPlainNumber(text)) return [];
  const query = parseQuery(text);
  if (query) {
    if (query.from.kind === "currency" && query.to.kind === "currency") {
      env.wantRates();
      const value = convertCurrency(env.rates(), query.value, query.from.code, query.to.code);
      if (value === null || !Number.isFinite(value)) return [];
      const amount = formatAmount(value);
      return [item(text, `${amount} ${query.to.code}`, amount.replace(/,/g, ""), "currency", locale)];
    }
    if (query.from.kind === "unit" && query.to.kind === "unit") {
      const value = convertUnit(query.from.category, query.value, query.from.id, query.to.id);
      if (value === null || !Number.isFinite(value)) return [];
      const plain = formatPlain(value, env.digits());
      return [item(text, `${plain} ${targetName(query.to, locale)}`, plain, "unit", locale)];
    }
    return [];
  }
  if (!OPERATOR.test(text)) return [];
  const value = tryEvaluate(text);
  if (value === null || !Number.isFinite(value)) return [];
  const plain = formatPlain(value, env.digits());
  return plain === text ? [] : [item(text, plain, plain, "calc", locale)];
}

function lacksRates(raw: string, env: CalculatorEnv): boolean {
  const text = raw.trim();
  if (!/\d/.test(text)) return false;
  const query = parseQuery(text);
  if (!query || query.from.kind !== "currency" || query.to.kind !== "currency") return false;
  return convertCurrency(env.rates(), 1, query.from.code, query.to.code) === null;
}

export async function searchCalculator(raw: string, locale: Locale, env: CalculatorEnv): Promise<CalculatorSearchItem[]> {
  const found = calculate(raw, locale, env);
  if (found.length > 0 || !lacksRates(raw, env)) return found;
  try {
    await env.wantRates();
  } catch {
    return [];
  }
  return calculate(raw, locale, { ...env, wantRates: () => undefined });
}

export function calculatorSearchSource(env: CalculatorEnv): CalculatorSearchSource {
  return {
    id: SEARCH_SOURCE_ID,
    label: { "zh-CN": "计算", en: "Calculator" },
    icon: "calculator",
    order: 20,
    timeoutMs: 2500,
    search: ({ text: typed, locale, id }) => {
      const lang: Locale = locale === "en" ? "en" : "zh-CN";
      const text = PINNED.exec(id ?? "")?.[1] ?? typed;
      return lacksRates(text, env) ? searchCalculator(text, lang, env) : calculate(text, lang, env);
    },
  };
}
