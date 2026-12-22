const LABEL = { "zh-CN": "剪贴板", en: "Clipboard" };
const FAVORITE = { "zh-CN": "收藏", en: "Favorite" };
const MASK = "••••••••";
const ITEMS = 50;
const TITLE = 120;

export const CLIPBOARD_SOURCE = "clipboard";

const pick = (text, locale) => (locale === "en" ? text.en : text["zh-CN"]);

function titleOf(text) {
  const line = text.split(/\r?\n/).map((part) => part.trim()).find(Boolean) ?? "";
  return line.length > TITLE ? `${line.slice(0, TITLE)}…` : line;
}

function timeOf(at, locale) {
  if (!at) return null;
  return new Date(at).toLocaleString(locale === "en" ? "en-US" : "zh-CN", { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function clipboardSearchItems(answer, locale) {
  const items = [];
  for (const item of Array.isArray(answer?.items) ? answer.items : []) {
    if (item.truncated || !item.text.trim() || item.text.endsWith(MASK)) continue;
    const title = titleOf(item.text);
    const lines = item.text.trim().split(/\r?\n/).length;
    const parts = [item.favorite ? pick(FAVORITE, locale) : null, timeOf(item.copiedAt, locale), lines > 1 ? `${lines} ${locale === "en" ? "lines" : "行"}` : null].filter(Boolean);
    items.push({ id: item.id, title, ...(parts.length ? { subtitle: parts.join(" · ") } : {}), icon: "clipboard", ...(item.text.length > title.length ? { keywords: [item.text.slice(0, 64)] } : {}), copy: item.text });
  }
  return items;
}

export function clipboardSearchSource(history, access) {
  return {
    id: CLIPBOARD_SOURCE,
    label: LABEL,
    icon: "clipboard",
    order: 50,
    cacheMs: 0,
    access,
    items: async ({ locale }) => clipboardSearchItems(await history(ITEMS), locale),
  };
}
