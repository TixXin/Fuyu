export const VIEW_PROTOCOL_VERSION = "fuyu-view/v1";

export const VIEW_TONES = Object.freeze(["neutral", "accent", "success", "warning", "danger", "info"]);

export const LEGACY_TONE_MAP = Object.freeze({
  default: "neutral",
  neutral: "neutral",
  accent: "accent",
  success: "success",
  warning: "warning",
  danger: "danger",
  info: "info",
});

export const VIEW_BLOCK_TYPES = Object.freeze(["metric", "list", "grid", "detail", "form", "controls", "stack"]);

export const VIEW_ACTION_DISPATCH_KINDS = Object.freeze(["command", "callback", "copy", "openUrl", "intent"]);

export const VIEW_CONTROL_KINDS = Object.freeze(["button", "toggle", "slider"]);

export const VIEW_FORM_FIELD_TYPES = Object.freeze(["text", "textarea", "number", "checkbox", "select", "date"]);

export const VIEW_GRID_COLUMNS = Object.freeze([3, 4, 5, 6]);

export const VIEW_GRID_ASPECTS = Object.freeze(["1", "3/2", "2/3", "4/3", "16/9"]);

export const VIEW_STACK_DIRECTIONS = Object.freeze(["vertical", "horizontal"]);

export const VIEW_STACK_GAPS = Object.freeze(["none", "xs", "sm", "md", "lg"]);

export const VIEW_TREND_DIRECTIONS = Object.freeze(["up", "down", "flat"]);

export const VIEW_SAFETY_LEVELS = Object.freeze(["read", "write", "control"]);

export const VIEW_RESERVED_SHORTCUTS = Object.freeze(["mod+k", "escape", "enter", "mod+tab"]);

export const VIEW_LIMITS = Object.freeze({
  bytes: 1_000_000,
  maxDepth: 4,
  maxNodes: 500,
  sections: 20,
  items: 500,
  actions: 10,
  accessories: 3,
  metadata: 30,
  fields: 30,
  controls: 12,
  markdown: 100_000,
  textLength: 2_000,
  titleLength: 160,
  idLength: 64,
  urlLength: 2_048,
  staleMinMs: 10_000,
  staleMaxMs: 86_400_000,
  timelineEntries: 24,
});

const DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp|avif);base64,[A-Za-z0-9+/=]+$/i;
const SAFE_RELATIVE_RE = /^(?:\.\/)?[A-Za-z0-9._-]+(?:\/[A-Za-z0-9._-]+)*$/;

export function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function normalizeTone(tone, fallback = "neutral") {
  if (typeof tone === "string" && Object.hasOwn(LEGACY_TONE_MAP, tone)) {
    return LEGACY_TONE_MAP[tone];
  }
  return Object.hasOwn(LEGACY_TONE_MAP, fallback) ? LEGACY_TONE_MAP[fallback] : "neutral";
}

export function resolveViewText(text, locale = "zh-CN", fallback = "") {
  if (typeof text === "string") return text.length > 0 ? text : fallback;
  if (!isPlainObject(text)) return fallback;
  const direct = text[locale];
  if (typeof direct === "string" && direct.length > 0) return direct;
  const baseLocale = typeof locale === "string" ? locale.split("-")[0] : "";
  if (baseLocale && typeof text[baseLocale] === "string" && text[baseLocale].length > 0) {
    return text[baseLocale];
  }
  if (baseLocale === "zh" && typeof text["zh-CN"] === "string" && text["zh-CN"].length > 0) {
    return text["zh-CN"];
  }
  if (typeof text["zh-CN"] === "string" && text["zh-CN"].length > 0) return text["zh-CN"];
  if (typeof text.en === "string" && text.en.length > 0) return text.en;
  for (const value of Object.values(text)) {
    if (typeof value === "string" && value.length > 0) return value;
  }
  return fallback;
}

export function normalizeViewIcon(icon) {
  if (icon === undefined || icon === null) return null;
  if (typeof icon === "string") {
    const trimmed = icon.trim();
    if (!trimmed) return null;
    if (trimmed.startsWith("emoji:")) {
      const emoji = trimmed.slice(6).trim();
      return emoji ? { emoji } : null;
    }
    return { name: trimmed };
  }
  if (!isPlainObject(icon)) return null;
  if (typeof icon.name === "string" && icon.name.trim()) return { name: icon.name.trim() };
  if (typeof icon.url === "string" && icon.url.trim()) return { url: icon.url.trim() };
  if (typeof icon.image === "string" && icon.image.trim()) return { url: icon.image.trim() };
  if (typeof icon.emoji === "string" && icon.emoji.trim()) return { emoji: icon.emoji.trim() };
  return null;
}

export function isSafeViewUrl(url, { allowDataImage = false, allowRelative = false } = {}) {
  if (typeof url !== "string") return false;
  const trimmed = url.trim();
  if (!trimmed || trimmed.length > VIEW_LIMITS.urlLength) return false;
  if (allowDataImage && DATA_IMAGE_RE.test(trimmed)) return true;
  if (allowRelative && !trimmed.includes(":") && !trimmed.startsWith("/") && !trimmed.includes("..") && SAFE_RELATIVE_RE.test(trimmed)) {
    return true;
  }
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "https:" || parsed.protocol === "http:";
  } catch {
    return false;
  }
}

export function actionSafetyLevel(action) {
  if (isPlainObject(action) && typeof action.safetyLevel === "string" && VIEW_SAFETY_LEVELS.includes(action.safetyLevel)) {
    return action.safetyLevel;
  }
  const dispatchKind = isPlainObject(action?.dispatch) ? action.dispatch.kind : null;
  if (dispatchKind === "copy" || dispatchKind === "openUrl") return "read";
  if (action?.destructive === true || normalizeTone(action?.tone, "neutral") === "danger") return "control";
  return "write";
}

function clean(fields) {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined));
}

export function createViewDocument(block, options = {}) {
  return clean({
    protocol: VIEW_PROTOCOL_VERSION,
    id: options.id,
    title: options.title,
    subtitle: options.subtitle,
    staleAfterMs: options.staleAfterMs,
    safetyLevel: options.safetyLevel,
    block,
    timeline: options.timeline,
    actions: options.actions,
    metadata: options.metadata,
  });
}

export function metricBlock(fields) {
  return clean({
    ...fields,
    type: "metric",
    tone: fields.tone === undefined ? undefined : normalizeTone(fields.tone),
  });
}

export function listBlock(fields) {
  return clean({ ...fields, type: "list" });
}

export function gridBlock(fields) {
  return clean({ ...fields, type: "grid" });
}

export function detailBlock(fields) {
  return clean({ ...fields, type: "detail" });
}

export function formBlock(fields) {
  return clean({ ...fields, type: "form" });
}

export function controlsBlock(fields) {
  return clean({ ...fields, type: "controls" });
}

export function stackBlock(fields) {
  return clean({ direction: "vertical", ...fields, type: "stack" });
}

export function viewAction(fields) {
  return clean({
    ...fields,
    tone: fields.tone === undefined ? undefined : normalizeTone(fields.tone),
  });
}
