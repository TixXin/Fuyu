import { LIMITS, catalogItemOf, kindOf, queryItemOf, runResultOf, searchError, sourceOf } from "./spec.mjs";

export const CATALOG_WAIT_MS = 1500;
export const FIRST_WAIT_MS = 250;
export const LATE_KEEP_MS = 5000;
export const RUN_TIMEOUT_MS = 10_000;
export const REMEMBERED_RESULTS = 500;

const TIMEOUT = Symbol("timeout");
const LOCALES = new Set(["zh-CN", "en"]);

const keyOf = (source, id) => `${source}\u0000${id}`;
const localeOf = (value) => (LOCALES.has(value) ? value : "zh-CN");
const messageOf = (error) => String(error?.message ?? error).slice(0, 200);

export function createSearchRegistry({ schedule, onChange = () => {}, onResults = () => {}, now = Date.now } = {}) {
  if (typeof schedule !== "function") throw new TypeError("createSearchRegistry needs schedule(callback, ms)");
  const entries = new Map();
  const remembered = new Map();
  let current = null;

  const wait = (promise, ms) =>
    new Promise((resolve, reject) => {
      const cancel = schedule(() => resolve(TIMEOUT), ms);
      promise.then(
        (value) => {
          cancel();
          resolve(value);
        },
        (error) => {
          cancel();
          reject(error);
        },
      );
    });

  const relabel = () => {
    const claimed = new Set();
    for (const entry of entries.values()) {
      const keyword = entry.source.keyword;
      entry.keywordTaken = keyword !== null && claimed.has(keyword);
      if (keyword !== null) claimed.add(keyword);
    }
  };

  const info = (entry) => ({
    id: entry.source.id,
    label: entry.source.label,
    icon: entry.source.icon,
    keyword: entry.keywordTaken ? null : entry.source.keyword,
    keywordTaken: entry.keywordTaken,
    order: entry.source.order,
    kind: kindOf(entry.source),
    lastError: entry.lastError,
    lastMs: entry.lastMs,
    plugin: entry.owner,
  });

  const sources = () => [...entries.values()].map(info).sort((a, b) => a.order - b.order || a.id.localeCompare(b.id));

  const remember = (entry, raw, item) => {
    const key = keyOf(entry.source.id, item.id);
    remembered.delete(key);
    remembered.set(key, { entry, raw });
    while (remembered.size > REMEMBERED_RESULTS) remembered.delete(remembered.keys().next().value);
  };

  const track = (entry, started, error) => {
    entry.lastMs = now() - started;
    entry.lastError = error;
  };

  function register(spec, owner = null) {
    const source = sourceOf(spec);
    if (entries.has(source.id)) throw searchError("conflict", `the search source ${source.id} is already registered`);
    const entry = { source, owner: typeof owner === "string" && owner ? owner : null, keywordTaken: false, cache: null, loading: null, version: 0, lastError: null, lastMs: null };
    entries.set(source.id, entry);
    relabel();
    onChange();
    return () => {
      if (entries.get(source.id) !== entry) return;
      entries.delete(source.id);
      for (const [key, value] of remembered) if (value.entry === entry) remembered.delete(key);
      relabel();
      onChange();
    };
  }

  function changed(id) {
    const entry = entries.get(id);
    if (!entry || !entry.source.items) return false;
    entry.version += 1;
    if (entry.cache) entry.cache.stale = true;
    onChange();
    return true;
  }

  function load(entry, locale) {
    const cache = entry.cache;
    if (cache && !cache.stale && cache.locale === locale && now() - cache.at < (cache.late ? Math.max(LATE_KEEP_MS, entry.source.cacheMs) : entry.source.cacheMs)) {
      cache.late = false;
      return Promise.resolve(cache);
    }
    if (entry.loading?.locale === locale && entry.loading.version === entry.version) return entry.loading.promise;
    const started = now();
    const version = entry.version;
    const newer = () => (entry.loading && entry.loading.promise !== promise && entry.loading.locale === locale ? entry.loading.promise : null);
    const promise = Promise.resolve()
      .then(() => entry.source.items({ locale }))
      .then(
        (raw) => {
          const items = [];
          const byId = new Map();
          for (const value of Array.isArray(raw) ? raw.slice(0, LIMITS.catalogItems) : []) {
            const item = catalogItemOf(entry.source.id, value);
            if (!item || byId.has(item.id)) continue;
            items.push(item);
            byId.set(item.id, value);
          }
          track(entry, started, null);
          if (version < entry.version) {
            const next = newer();
            if (next) return next;
          }
          const late = entry.loading?.promise === promise && entry.loading.late;
          if (entries.get(entry.source.id) !== entry) return entry.cache;
          const loaded = { items, byId, locale, at: now(), stale: version < entry.version, late, version };
          if (entry.cache && entry.cache.version > version) return entry.cache.locale === locale ? entry.cache : loaded;
          entry.cache = loaded;
          if (late) onChange();
          return entry.cache;
        },
        (error) => {
          track(entry, started, messageOf(error));
          return entry.cache;
        },
      )
      .finally(() => {
        if (entry.loading?.promise === promise) entry.loading = null;
      });
    entry.loading = { locale, promise, version, late: false };
    return promise;
  }

  async function openTo(entry, caller) {
    try {
      await entry.source.access?.(caller);
      return true;
    } catch {
      return false;
    }
  }

  async function reachable(list, caller) {
    const open = await Promise.all(list.map((entry) => openTo(entry, caller)));
    return list.filter((_, index) => open[index]);
  }

  async function catalog(params = {}, caller = {}) {
    const locale = localeOf(params?.locale);
    const loadInTime = async (entry) => {
      const cache = await wait(load(entry, locale), CATALOG_WAIT_MS);
      if (cache === TIMEOUT && entry.loading) entry.loading.late = true;
      return cache;
    };
    const listed = await reachable([...entries.values()].filter((entry) => entry.source.items), caller);
    const loaded = await Promise.all(listed.map((entry) => loadInTime(entry).catch(() => null)));
    const items = loaded.flatMap((cache) => (cache && cache !== TIMEOUT ? cache.items : []));
    return { sources: sources(), items };
  }

  function ask(entry, text, locale, signal, id) {
    const started = now();
    const task = Promise.resolve().then(() => entry.source.search(id === undefined ? { text, locale } : { text, locale, id }, { signal, limit: LIMITS.queryItems }));
    return wait(task, entry.source.timeoutMs).then(
      (raw) => {
        if (raw === TIMEOUT) {
          track(entry, started, "timeout");
          return [];
        }
        track(entry, started, null);
        if (signal.aborted) return [];
        const items = [];
        const seen = new Set();
        for (const value of Array.isArray(raw) ? raw.slice(0, LIMITS.queryItems) : []) {
          const item = queryItemOf(entry.source.id, value);
          if (!item || seen.has(item.id)) continue;
          seen.add(item.id);
          items.push(item);
          remember(entry, value, item);
        }
        return items;
      },
      (error) => {
        track(entry, started, messageOf(error));
        return [];
      },
    );
  }

  async function query({ seq, text, source, locale }) {
    current?.controller.abort();
    const controller = new AbortController();
    current = { seq, controller };
    const wanted = [...entries.values()].filter(
      (entry) => entry.source.search && (source === null || entry.source.id === source) && text.length >= entry.source.minLength,
    );
    if (text === "" || wanted.length === 0) return { seq, items: [], pending: [] };
    const answered = new Map();
    const pending = new Set(wanted.map((entry) => entry.source.id));
    let early = true;
    const tasks = wanted.map((entry) =>
      ask(entry, text, localeOf(locale), controller.signal).then((items) => {
        const id = entry.source.id;
        pending.delete(id);
        if (early) answered.set(id, items);
        else if (!controller.signal.aborted && current?.seq === seq) onResults({ seq, source: id, items });
      }),
    );
    await wait(Promise.all(tasks), FIRST_WAIT_MS);
    early = false;
    return { seq, items: [...answered.values()].flat(), pending: [...pending] };
  }

  const handedOut = (entry, id) => {
    const kept = remembered.get(keyOf(entry.source.id, id));
    return entry.cache?.byId.get(id) ?? (kept?.entry === entry ? kept.raw : undefined);
  };

  async function run({ source, id, title = "", text, locale }, caller = {}) {
    const entry = entries.get(source);
    if (!entry) throw searchError("not-found", `no search source ${source}`);
    await entry.source.access?.(caller);
    let raw = handedOut(entry, id);
    if (raw === undefined && entry.source.search && title !== "") {
      await ask(entry, title, localeOf(locale), new AbortController().signal, id);
      raw = handedOut(entry, id);
    }
    if (raw === undefined) throw searchError("not-found", `${source} gave no result ${id} lately`);
    if (!entry.source.run) {
      if (typeof raw?.copy === "string" && raw.copy !== "") return runResultOf({ copy: raw.copy });
      throw searchError("not-found", `${source} cannot run ${id}`);
    }
    let value;
    try {
      value = await wait(Promise.resolve().then(() => entry.source.run(raw, { locale: localeOf(locale), text })), RUN_TIMEOUT_MS);
    } catch (error) {
      throw searchError("failed", messageOf(error));
    }
    if (value === TIMEOUT) throw searchError("timeout", `${source} did not finish running ${id} within ${RUN_TIMEOUT_MS} ms`);
    return runResultOf(value);
  }

  function cancel() {
    current?.controller.abort();
    current = null;
  }

  return Object.freeze({ register, changed, sources, catalog, query, run, cancel });
}
