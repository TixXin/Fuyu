export const ICONS = Object.freeze([
  "app-window",
  "file",
  "folder",
  "terminal",
  "calculator",
  "clipboard",
  "list-todo",
  "notebook",
  "globe",
  "search",
  "zap",
  "star",
  "settings",
  "music",
  "calendar",
  "wand",
  "store",
]);

export const LIMITS = Object.freeze({
  catalogItems: 2000,
  queryItems: 20,
  idLength: 200,
  titleLength: 200,
  subtitleLength: 300,
  keywords: 16,
  keywordLength: 64,
  textLength: 500,
  messageLength: 120,
  copyLength: 100_000,
  defaultTimeoutMs: 800,
  maxTimeoutMs: 3000,
  maxCacheMs: 60_000,
  defaultOrder: 100,
});

const ICON_SET = new Set(ICONS);
const KEYWORD = /^[a-z0-9]{1,12}$/;
const ITEM_KEYWORD = /^[^\s{}|]{1,16}$/u;

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value, max) => (typeof value === "string" ? value.trim().slice(0, max) : "");

export function searchError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function iconOf(value) {
  if (typeof value !== "string") return null;
  const icon = value.trim();
  if (ICON_SET.has(icon)) return icon;
  if (/^emoji:.{1,8}$/u.test(icon)) return icon;
  if (/^text:.{1,3}$/u.test(icon)) return icon;
  return null;
}

export function keywordOf(value) {
  if (typeof value !== "string") return null;
  const keyword = value.trim().toLowerCase();
  return KEYWORD.test(keyword) ? keyword : null;
}

export function itemKeywordOf(value) {
  if (typeof value !== "string") return null;
  const keyword = value.trim().toLowerCase();
  return ITEM_KEYWORD.test(keyword) ? keyword : null;
}

function labelOf(value) {
  if (!isObject(value)) return null;
  const zh = text(value["zh-CN"], 40);
  const en = text(value.en, 40);
  return zh && en ? Object.freeze({ "zh-CN": zh, en }) : null;
}

const clamp = (value, low, high, fallback) => (typeof value === "number" && Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : fallback);

export function sourceOf(spec) {
  if (!isObject(spec)) throw searchError("bad-params", "searchSources.register needs a source object");
  const id = text(spec.id, 120);
  if (!id) throw searchError("bad-params", "a search source needs a non-empty string id");
  const label = labelOf(spec.label);
  if (!label) throw searchError("bad-params", `search source ${id} needs label { "zh-CN", en }`);
  const items = typeof spec.items === "function" ? spec.items : null;
  const search = typeof spec.search === "function" ? spec.search : null;
  if (!items && !search) throw searchError("bad-params", `search source ${id} needs items() or search()`);
  if (spec.run !== undefined && typeof spec.run !== "function") throw searchError("bad-params", `search source ${id}: run must be a function`);
  return Object.freeze({
    id,
    label,
    icon: iconOf(spec.icon),
    keyword: keywordOf(spec.keyword),
    order: clamp(spec.order, -1000, 1000, LIMITS.defaultOrder),
    minLength: Math.round(clamp(spec.minLength, 1, 50, 1)),
    timeoutMs: Math.round(clamp(spec.timeoutMs, 50, LIMITS.maxTimeoutMs, LIMITS.defaultTimeoutMs)),
    cacheMs: Math.round(clamp(spec.cacheMs, 0, LIMITS.maxCacheMs, LIMITS.maxCacheMs)),
    items,
    search,
    run: typeof spec.run === "function" ? spec.run : null,
    access: typeof spec.access === "function" ? spec.access : null,
  });
}

export function kindOf(source) {
  if (source.items && source.search) return "both";
  return source.items ? "catalog" : "query";
}

function keywordsOf(value) {
  if (!Array.isArray(value)) return null;
  const words = value.map((word) => text(word, LIMITS.keywordLength)).filter(Boolean).slice(0, LIMITS.keywords);
  return words.length > 0 ? words : null;
}

function baseItem(sourceId, raw) {
  if (!isObject(raw)) return null;
  const id = typeof raw.id === "string" ? raw.id.slice(0, LIMITS.idLength) : typeof raw.id === "number" && Number.isFinite(raw.id) ? String(raw.id) : "";
  const title = text(raw.title, LIMITS.titleLength);
  if (!id || !title) return null;
  const item = { source: sourceId, id, title };
  const subtitle = text(raw.subtitle, LIMITS.subtitleLength);
  if (subtitle) item.subtitle = subtitle;
  const icon = iconOf(raw.icon);
  if (icon) item.icon = icon;
  const dedupe = text(raw.dedupe, 500);
  if (dedupe) item.dedupe = dedupe;
  return item;
}

export function catalogItemOf(sourceId, raw) {
  const item = baseItem(sourceId, raw);
  if (!item) return null;
  const keywords = keywordsOf(raw.keywords);
  if (keywords) item.keywords = keywords;
  const keyword = itemKeywordOf(raw.keyword);
  if (keyword) item.keyword = keyword;
  return item;
}

export function queryItemOf(sourceId, raw) {
  const item = baseItem(sourceId, raw);
  if (!item) return null;
  item.score = clamp(raw.score, 0, 1, 0.5);
  return item;
}

export function runResultOf(value) {
  const result = isObject(value) ? value : {};
  const message = text(result.message, LIMITS.messageLength) || null;
  const page = typeof result.page === "string" && result.page.trim() ? result.page.trim().slice(0, 120) : null;
  const copy = typeof result.copy === "string" && result.copy !== "" ? result.copy.slice(0, LIMITS.copyLength) : null;
  return { keepOpen: result.keepOpen === true || message !== null, message, page, copy };
}

export function queryParamsOf(params) {
  if (!isObject(params)) throw searchError("bad-params", "search/v1 query takes { seq, text, source? }");
  const { seq, source } = params;
  if (!Number.isSafeInteger(seq) || seq < 0) throw searchError("bad-params", "search/v1 query needs a whole number seq");
  if (typeof params.text !== "string") throw searchError("bad-params", "search/v1 query needs text");
  if (source !== undefined && source !== null && typeof source !== "string") throw searchError("bad-params", "search/v1 query: source must be a string");
  return { seq, text: params.text.trim().slice(0, LIMITS.textLength), source: typeof source === "string" && source ? source : null, locale: params.locale };
}

export function runParamsOf(params) {
  if (!isObject(params) || typeof params.source !== "string" || typeof params.id !== "string" || !params.source || !params.id) {
    throw searchError("bad-params", "search/v1 run takes { source, id, title?, text? }");
  }
  const input = typeof params.text === "string" ? params.text.trim().slice(0, LIMITS.textLength) : "";
  return { source: params.source, id: params.id, title: text(params.title, LIMITS.titleLength), text: input, locale: params.locale };
}

export function openParamsOf(params) {
  if (params === undefined || params === null) return { query: "" };
  if (!isObject(params)) throw searchError("bad-params", "search/v1 open takes { query? }");
  const { query } = params;
  if (query !== undefined && query !== null && typeof query !== "string") throw searchError("bad-params", "search/v1 open: query must be a string");
  return { query: typeof query === "string" ? query.replace(/\s+/g, " ").trim().slice(0, LIMITS.textLength) : "" };
}
