import { langOf } from "./entries.mjs";
import { pickText } from "./gate.mjs";
import { inputMatches } from "./match.mjs";

export const SEARCH_SOURCE = "actions";
export const SEARCH_ORDER = 50;
export const SEARCH_MATCH_SCORE = 0.65;
export const SEARCH_RUN_WAIT_MS = 8000;

const LABEL = Object.freeze({ "zh-CN": "动作", en: "Actions" });
const ASKING = new Set(["needs-params", "needs-secrets", "needs-confirm"]);
const LATER = Symbol("later");
const MAX_KEYWORDS = 16;
const TITLE_IN_MESSAGE = 40;

const short = (text) => {
  const chars = Array.from(text);
  return chars.length > TITLE_IN_MESSAGE ? `${chars.slice(0, TITLE_IN_MESSAGE - 1).join("")}…` : text;
};

const MESSAGES = {
  needsText: {
    "zh-CN": (title, keyword) => (keyword ? `「${title}」要接文字：输入 ${keyword} 加空格，再接文字` : `「${title}」要接一段文字`),
    en: (title, keyword) => (keyword ? `"${title}" needs text: type ${keyword}, a space, then the text` : `"${title}" needs some text`),
  },
  noMatch: {
    "zh-CN": (title) => `「${title}」用不了这段文字`,
    en: (title) => `"${title}" does not take this text`,
  },
};

export function searchable(record) {
  return Boolean(record) && record.available && !record.disabled && !record.revoked && record.summary.surfaces.includes("search");
}

const keywordOf = (doc) => (typeof doc.keyword === "string" && doc.keyword !== "" ? doc.keyword.toLowerCase() : null);

function titleOf(doc, lang) {
  return pickText(doc.title, lang).trim() || doc.id;
}

function baseItem(doc, lang) {
  const keyword = keywordOf(doc);
  const description = doc.description === undefined ? "" : pickText(doc.description, lang).trim();
  const subtitle = [description, keyword ? `${keyword} …` : ""].filter(Boolean).join(" · ");
  return {
    id: doc.id,
    title: titleOf(doc, lang),
    ...(subtitle ? { subtitle } : {}),
    ...(typeof doc.icon === "string" ? { icon: doc.icon } : {}),
    dedupe: `action:${doc.id}`,
  };
}

export function actionSearchItem(doc, locale) {
  const lang = langOf(locale);
  const other = pickText(doc.title, lang === "en" ? "zh-CN" : "en").trim();
  const keywords = [...new Set([other, ...(doc.keywords ?? [])].filter((word) => typeof word === "string" && word !== ""))].slice(0, MAX_KEYWORDS);
  const keyword = keywordOf(doc);
  return { ...baseItem(doc, lang), ...(keywords.length ? { keywords } : {}), ...(keyword ? { keyword } : {}) };
}

export function fitsTyped(record, text) {
  return record.summary.input === "text" && record.doc.accepts?.match !== undefined && inputMatches(record.doc.accepts, text);
}

export function refusalOf(record, text, locale) {
  if (record.summary.input !== "text") return null;
  const lang = langOf(locale);
  const title = short(titleOf(record.doc, lang));
  if (text.trim() === "") return MESSAGES.needsText[lang](title, keywordOf(record.doc));
  if (!inputMatches(record.doc.accepts, text)) return MESSAGES.noMatch[lang](title);
  return null;
}

export function actionSearchSource({ records, ready = () => undefined, launch, schedule, waitMs = SEARCH_RUN_WAIT_MS }) {
  const listed = () => [...records.values()].filter(searchable);
  const settle = async (started) => {
    let cancel = () => undefined;
    const later = new Promise((resolve) => {
      cancel = schedule(() => resolve(LATER), waitMs) ?? cancel;
    });
    try {
      return await Promise.race([started, later]);
    } finally {
      cancel();
    }
  };
  return {
    id: SEARCH_SOURCE,
    label: LABEL,
    icon: "wand",
    order: SEARCH_ORDER,
    cacheMs: 0,
    items: async ({ locale }) => {
      await ready();
      return listed().map((record) => actionSearchItem(record.doc, locale));
    },
    search: async ({ text, locale }) => {
      await ready();
      const lang = langOf(locale);
      return listed()
        .filter((record) => fitsTyped(record, text))
        .map((record) => ({ ...baseItem(record.doc, lang), score: SEARCH_MATCH_SCORE }));
    },
    run: async (item, context) => {
      await ready();
      const record = records.get(item?.id);
      if (!searchable(record)) throw Object.assign(new Error(`the action ${item?.id} is gone or turned off`), { code: "not-found" });
      const text = typeof context?.text === "string" ? context.text : "";
      const refusal = refusalOf(record, text, context?.locale);
      if (refusal) return { message: refusal };
      const started = launch(record.doc.id, { input: record.summary.input === "text" ? text : "", surface: "search" });
      const result = await settle(started);
      if (result === LATER) {
        started.catch(() => undefined);
        return {};
      }
      return ASKING.has(result.state) ? { keepOpen: true } : {};
    },
  };
}
