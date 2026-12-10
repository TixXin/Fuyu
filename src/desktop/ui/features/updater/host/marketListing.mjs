import { MAX_SCREENSHOTS } from "../../../../../../packages/plugin-market/src/index.mjs";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

const timeOf = (value) => {
  const time = typeof value === "string" ? Date.parse(value) : NaN;
  return Number.isFinite(time) ? time : null;
};

export function pluginKeywords(raw) {
  return Array.isArray(raw) ? raw.filter((item) => typeof item === "string" && item.trim()).map((item) => item.trim()) : [];
}

export function versionIcon(entry) {
  const url = isObject(entry?.icon) ? entry.icon.url : null;
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

export function pluginIcon(plugin, preferred) {
  const own = versionIcon(preferred);
  if (own) return own;
  for (const entry of Array.isArray(plugin?.versions) ? plugin.versions : []) {
    const url = versionIcon(entry);
    if (url) return url;
  }
  return null;
}

const captionOf = (value) => {
  if (!isObject(value)) return null;
  const caption = Object.fromEntries(Object.entries(value).filter(([, text]) => typeof text === "string" && text.trim()));
  return Object.keys(caption).length > 0 ? caption : null;
};

export function versionScreenshots(entry) {
  const list = Array.isArray(entry?.screenshots) ? entry.screenshots : [];
  return list.flatMap((shot) => {
    if (!isObject(shot) || typeof shot.url !== "string" || !shot.url.startsWith("https://")) return [];
    const caption = captionOf(shot.caption);
    return [caption ? { url: shot.url, caption } : { url: shot.url }];
  }).slice(0, MAX_SCREENSHOTS);
}

export function pluginScreenshots(plugin, preferred) {
  const own = versionScreenshots(preferred);
  if (own.length > 0) return own;
  for (const entry of Array.isArray(plugin?.versions) ? plugin.versions : []) {
    const shots = versionScreenshots(entry);
    if (shots.length > 0) return shots;
  }
  return [];
}

function earliest(entries) {
  let best = null;
  for (const entry of entries) {
    const time = timeOf(entry?.publishedAt);
    if (time !== null && (best === null || time < best.time)) best = { time, at: entry.publishedAt };
  }
  return best?.at ?? null;
}

export function firstPublishedAt(plugin) {
  return earliest(Array.isArray(plugin?.versions) ? plugin.versions : []);
}

export function marketSince(doc) {
  const plugins = Array.isArray(doc?.plugins) ? doc.plugins : [];
  return earliest(plugins.flatMap((plugin) => (Array.isArray(plugin?.versions) ? plugin.versions : [])));
}

export function packageIcon(raw) {
  if (typeof raw !== "string") return undefined;
  const text = raw.trim().replace(/^\.\//, "");
  if (!text || text.startsWith("/") || text.includes("\\") || text.includes(":") || /[\u0000-\u001f\u007f]/.test(text)) return undefined;
  const parts = text.split("/");
  if (parts.some((part) => !part || part === "." || part === "..")) return undefined;
  return parts.join("/");
}

const names = (value) => (Array.isArray(value) ? value.filter((item) => typeof item === "string" && item) : []);

export function packageReach(fuyu) {
  const inject = fuyu?.inject;
  const services = Array.isArray(inject) ? names(inject) : isObject(inject) ? [...names(inject.required), ...names(inject.optional)] : [];
  return { slots: names(fuyu?.slots), services, config: fuyu?.config !== undefined && fuyu?.config !== null };
}

const PLUGIN_KINDS = new Set(["island", "desktop-widget", "hybrid"]);
const DESKTOP_WIDGET_SIZES = new Set(["s", "m", "l", "w", "xl"]);
const CURATION_TIERS = new Set(["official", "recommended", "verified", "community"]);

export function pluginKind(manifest) {
  return typeof manifest?.kind === "string" && PLUGIN_KINDS.has(manifest.kind) ? manifest.kind : undefined;
}

export function pluginDesktopWidgets(manifest) {
  if (!isObject(manifest?.desktopWidgets)) return undefined;
  const dw = manifest.desktopWidgets;
  const out = {};
  if (typeof dw.defaultSize === "string" && DESKTOP_WIDGET_SIZES.has(dw.defaultSize)) out.defaultSize = dw.defaultSize;
  if (typeof dw.resizable === "boolean") out.resizable = dw.resizable;
  if (typeof dw.supportsFrameless === "boolean") out.supportsFrameless = dw.supportsFrameless;
  if (typeof dw.lockChrome === "boolean") out.lockChrome = dw.lockChrome;
  return Object.keys(out).length > 0 ? out : undefined;
}

export function pluginCuration(plugin, official) {
  const raw = plugin?.curation;
  if (!isObject(raw) || typeof raw.tier !== "string" || !CURATION_TIERS.has(raw.tier)) return undefined;
  const tier = raw.tier === "official" && !official ? "community" : raw.tier;
  const reviewedBy = typeof raw.reviewedBy === "string" && raw.reviewedBy.trim() ? raw.reviewedBy.trim() : undefined;
  const reviewedAt = typeof raw.reviewedAt === "string" && timeOf(raw.reviewedAt) !== null ? raw.reviewedAt : undefined;
  const note = isObject(raw.note) && typeof raw.note["zh-CN"] === "string" && typeof raw.note.en === "string"
    ? { "zh-CN": raw.note["zh-CN"], en: raw.note.en }
    : undefined;
  return {
    tier,
    ...(reviewedBy ? { reviewedBy } : {}),
    ...(reviewedAt ? { reviewedAt } : {}),
    ...(note ? { note } : {}),
  };
}

export function pluginStats(plugin) {
  const raw = plugin?.stats;
  if (!isObject(raw)) return undefined;
  if (Number.isSafeInteger(raw.installs) && raw.installs >= 0) {
    return { installs: raw.installs };
  }
  return undefined;
}
