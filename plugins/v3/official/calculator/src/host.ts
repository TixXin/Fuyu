import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { openOwnFile, storedObject } from "../../../../../packages/own-data-file/src/index.mjs";
import { fetchLatestRates, resolveFetcher } from "./currency.ts";
import { islandApi } from "./island-api.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { EMPTY_RATES, METHODS, PAGE_ID, PLUGIN_NAME, TOPICS, defaultPrefs, mergePrefs, normalizePrefs, openingTab, type Prefs, type RatesSnapshot } from "./model.ts";
import { calculatorSearchSource, withSearchSources } from "./searchSource.ts";
import { COMMAND_TITLES } from "./text.ts";

export const name = PLUGIN_NAME;
export const inject = { clients: null, commands: null, island: { required: false }, http: { required: false } };

function readJson(file: string): unknown {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

function readRates(file: string): RatesSnapshot {
  const raw = readJson(file) as Partial<RatesSnapshot> | null;
  if (!raw || typeof raw !== "object" || !raw.rates || typeof raw.rates !== "object") return { ...EMPTY_RATES };
  return {
    ...EMPTY_RATES,
    rates: raw.rates as Record<string, number>,
    updatedAt: typeof raw.updatedAt === "number" ? raw.updatedAt : null,
    fetchedAt: typeof raw.fetchedAt === "number" ? raw.fetchedAt : null,
  };
}

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function apply(ctx: Context) {
  bindLocale(ctx);
  const file = openOwnFile<Prefs>(join(ctx.dataDir, "prefs.json"), {
    parse: (raw) => normalizePrefs(storedObject(raw)),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    later: (run, ms) => ctx.setTimeout(run, ms),
    back: ({ value }) => {
      if (value) saved = prefs = value;
      ctx.clients.publish(TOPICS.prefs, prefs);
    },
  });
  const edit = file.editing(ctx.clients);
  const ratesFile = join(ctx.dataDir, "rates.json");
  let prefs: Prefs = file.load().value ?? defaultPrefs();
  let saved = prefs;
  let rates = readRates(ratesFile);
  let fetching: Promise<RatesSnapshot> | null = null;
  let writeSeq = 0;

  function writeStrict(file: string, data: unknown) {
    mkdirSync(ctx.dataDir, { recursive: true });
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

  function write(file: string, data: unknown) {
    try {
      writeStrict(file, data);
    } catch {
      void 0;
    }
  }

  function publishRates() {
    ctx.clients.publish(TOPICS.rates, rates);
    return rates;
  }

  async function fetchRates(): Promise<RatesSnapshot> {
    rates = { ...rates, loading: true, error: null };
    publishRates();
    try {
      const parsed = await fetchLatestRates(resolveFetcher(ctx));
      rates = { base: "USD", rates: parsed.rates, updatedAt: parsed.updatedAt, fetchedAt: Date.now(), loading: false, error: null };
      write(ratesFile, { base: rates.base, rates: rates.rates, updatedAt: rates.updatedAt, fetchedAt: rates.fetchedAt });
    } catch (reason) {
      rates = { ...rates, loading: false, error: errorText(reason) };
    }
    return publishRates();
  }

  function refresh(force: boolean): Promise<RatesSnapshot> | RatesSnapshot {
    if (fetching) return fetching;
    const fresh = rates.fetchedAt !== null && Date.now() - rates.fetchedAt < prefs.settings.ratesHours * 3_600_000;
    if (fresh && !force) return rates;
    fetching = fetchRates().finally(() => {
      fetching = null;
    });
    return fetching;
  }

  ctx.clients.handle(METHODS.prefs, () => ({ ...prefs, tab: openingTab(prefs) }));
  const change = async (patch: unknown) => {
    const next = mergePrefs(prefs, patch);
    prefs = next;
    try {
      await file.saveSoon(next);
      saved = next;
    } catch (error) {
      prefs = saved;
      ctx.clients.publish(TOPICS.settings, prefs.settings);
      throw error;
    }
    return prefs;
  };
  (ctx as unknown as { effect: (run: () => () => void) => void }).effect(() => () => file.flush());
  edit(METHODS.setSettings, (patch: unknown) => {
    const done = change({ settings: patch });
    ctx.clients.publish(TOPICS.settings, prefs.settings);
    return done;
  });
  edit(METHODS.setPrefs, change);
  ctx.clients.handle(METHODS.rates, () => {
    void refresh(false);
    return rates;
  });
  ctx.clients.handle(METHODS.refreshRates, () => refresh(true));

  withSearchSources(ctx, (api) =>
    api.register(
      calculatorSearchSource({
        digits: () => prefs.settings.digits,
        rates: () => rates.rates,
        wantRates: () => refresh(false),
      }),
    ),
  );

  const island = islandApi(ctx);
  if (island?.open) {
    const open = island.open.bind(island);
    ctx.commands.register("open", () => open(PAGE_ID), { title: COMMAND_TITLES.open });
  }
}
