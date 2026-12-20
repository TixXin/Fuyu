import { serviceError } from "../host/services.mjs";
import { SURFACE_GLOW_TONES, SURFACE_SERVICE_NAME, isSurfaceObject, surfaceFail } from "./islandSurfaceCommon.mjs";

export const SURFACE_BUILTIN_HOVER_CATEGORIES = Object.freeze(["agent", "music", "meeting", "todo", "unread", "timer", "calendar", "clock"]);
export const SURFACE_HOVER_CATEGORIES = Object.freeze(["plugin"]);
export const SURFACE_SEGMENT_KINDS = Object.freeze(["text", "icon", "progress", "countdown"]);
export const SURFACE_ACTION_ICONS = Object.freeze(["play", "pause", "next", "open"]);
export const DEFAULT_URGENT_HOVER_CARD_TTL_MS = 30_000;

const ICON_TOKEN = /^[a-z0-9-]{1,32}$/i;
const CUSTOM_PLUGIN_CATEGORY_RE = /^plugin(?::[a-z0-9-]{1,32})?$/;
const ENCODED_TRAVERSAL_RE = /%(?:2e|2f|5c|00|25)/i;
const RASTER_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp|avif);base64,[A-Za-z0-9+/=]+$/i;
const MAX_TEXT = 64;
const MAX_TITLE = 80;
const MAX_SUBTITLE = 120;
const MAX_BADGE = 24;
const MAX_LABEL = 24;
const MAX_SEGMENTS = 6;
const MAX_SEGMENT_TEXT = 32;
const MAX_COVER_URL_LEN = 262_144;
const MIN_LINE_TTL_MS = 1_000;
const MAX_LINE_TTL_MS = 3_600_000;
const MAX_URGENT_HOVER_CARD_TTL_MS = 300_000;
const ELEVATED_PERMISSION = "island:surface-elevated";

export function requiredText(value, method, field, max) {
  if (typeof value !== "string") throw surfaceFail(method, `${field} must be a string`);
  const trimmed = value.trim();
  if (!trimmed) throw surfaceFail(method, `${field} must not be empty`);
  return trimmed.slice(0, max);
}

export function optionalText(value, method, field, max) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string") throw surfaceFail(method, `${field} must be a string`);
  const trimmed = value.trim();
  return trimmed ? trimmed.slice(0, max) : undefined;
}

export function parseTtl(value, method, min, max, fallback = null) {
  if (value === undefined || value === null) return fallback;
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    throw surfaceFail(method, "ttlMs must be a positive number");
  }
  return Math.min(max, Math.max(min, Math.round(value)));
}

export function checkCommand(value, method, field, declared) {
  if (value === undefined || value === null) return undefined;
  const command = requiredText(value, method, field, 80);
  if (declared && Array.isArray(declared.commands) && !declared.commands.includes(command)) {
    throw surfaceFail(method, `${field} names ${JSON.stringify(command)}, which is not declared under fuyu.commands`);
  }
  return command;
}

function hostMatchesNetwork(hostname, network) {
  const lower = hostname.toLowerCase();
  return network.some((pattern) => {
    if (typeof pattern !== "string" || !pattern) return false;
    const rule = pattern.toLowerCase();
    return rule.startsWith("*.") ? lower.endsWith(rule.slice(1)) && lower.length > rule.length - 1 : lower === rule;
  });
}

function isOwnPluginAssetUrl(parsed, plugin) {
  const isPluginHost =
    (parsed.protocol === "fuyu-plugin:" && parsed.hostname === "localhost") ||
    (parsed.protocol === "http:" && parsed.hostname === "fuyu-plugin.localhost");
  if (!isPluginHost) return false;
  const rawPath = parsed.pathname;
  if (ENCODED_TRAVERSAL_RE.test(rawPath)) return false;
  let decoded;
  try {
    decoded = decodeURIComponent(rawPath);
  } catch {
    return false;
  }
  for (const path of [rawPath, decoded]) {
    if (path.includes("\\") || path.includes("\0")) return false;
    if (path.split("/").some((part) => part === ".." || part === ".")) return false;
  }
  const encodedPrefix = `/packages/${plugin}/`;
  return rawPath.startsWith(encodedPrefix) && decoded.startsWith(encodedPrefix) && decoded.length > encodedPrefix.length;
}

export function parseCoverUrl(value, method, plugin, declared) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string") throw surfaceFail(method, "cover must be a string URL");
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  if (trimmed.length > MAX_COVER_URL_LEN || /[\r\n\0]/.test(trimmed)) {
    throw surfaceFail(method, "cover URL is too large or contains invalid characters");
  }
  if (RASTER_DATA_IMAGE_RE.test(trimmed)) return trimmed;
  let parsed;
  try {
    parsed = new URL(trimmed);
  } catch {
    throw surfaceFail(method, "cover must be an authorized https:// URL, own plugin asset URL, or raster base64 data:image/* URL");
  }
  if (parsed.username || parsed.password) {
    throw surfaceFail(method, "cover URL must not include credentials");
  }
  if (isOwnPluginAssetUrl(parsed, plugin)) return trimmed;
  if (parsed.protocol === "https:") {
    const network = Array.isArray(declared?.network) ? declared.network : [];
    if (!hostMatchesNetwork(parsed.hostname, network)) {
      throw surfaceFail(method, `cover host ${JSON.stringify(parsed.hostname)} is not authorized in fuyu.network`);
    }
    return trimmed;
  }
  throw surfaceFail(method, "cover must be an authorized https:// URL, own plugin asset URL, or raster base64 data:image/* URL");
}

function parseTone(value, method, field) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string" || !SURFACE_GLOW_TONES.includes(value)) {
    throw surfaceFail(method, `${field} must be one of ${SURFACE_GLOW_TONES.join(", ")}`);
  }
  return value;
}

export function parseSegments(value, method) {
  if (value === undefined || value === null) return undefined;
  if (!Array.isArray(value) || value.length === 0) throw surfaceFail(method, "segments must be a non-empty array");
  if (value.length > MAX_SEGMENTS) throw surfaceFail(method, `segments accepts at most ${MAX_SEGMENTS} items`);
  return value.map((item, index) => {
    const field = `segments[${index}]`;
    if (!isSurfaceObject(item) || typeof item.kind !== "string" || !SURFACE_SEGMENT_KINDS.includes(item.kind)) {
      throw surfaceFail(method, `${field}.kind must be one of ${SURFACE_SEGMENT_KINDS.join(", ")}`);
    }
    if (item.kind === "text") {
      const text = requiredText(item.text, method, `${field}.text`, MAX_SEGMENT_TEXT);
      const tone = parseTone(item.tone, method, `${field}.tone`);
      return { kind: "text", text, ...(tone ? { tone } : {}) };
    }
    if (item.kind === "icon") {
      const icon = requiredText(item.icon, method, `${field}.icon`, 32);
      if (!ICON_TOKEN.test(icon)) throw surfaceFail(method, `${field}.icon must be 1-32 letters, digits or '-'`);
      const tone = parseTone(item.tone, method, `${field}.tone`);
      return { kind: "icon", icon, ...(tone ? { tone } : {}) };
    }
    if (item.kind === "progress") {
      if (typeof item.value !== "number" || !Number.isFinite(item.value) || item.value < 0 || item.value > 1) {
        throw surfaceFail(method, `${field}.value must be a finite number between 0 and 1`);
      }
      const label = optionalText(item.label, method, `${field}.label`, MAX_LABEL);
      return { kind: "progress", value: item.value, ...(label ? { label } : {}) };
    }
    if (typeof item.targetAt !== "number" || !Number.isFinite(item.targetAt) || item.targetAt < 0) {
      throw surfaceFail(method, `${field}.targetAt must be a non-negative finite number`);
    }
    const label = optionalText(item.label, method, `${field}.label`, MAX_LABEL);
    return { kind: "countdown", targetAt: Math.round(item.targetAt), ...(label ? { label } : {}) };
  });
}

export function summarizeSegments(segments, at) {
  const parts = [];
  for (const seg of segments) {
    if (seg.kind === "text") parts.push(seg.text);
    else if (seg.kind === "progress") parts.push(seg.label ? `${seg.label} ${Math.round(seg.value * 100)}%` : `${Math.round(seg.value * 100)}%`);
    else if (seg.kind === "countdown") {
      const sec = Math.max(0, Math.ceil((seg.targetAt - at) / 1_000));
      const mm = Math.floor(sec / 60);
      const ss = String(sec % 60).padStart(2, "0");
      parts.push(seg.label ? `${seg.label} ${mm}:${ss}` : `${mm}:${ss}`);
    }
  }
  return parts.join(" ").trim().slice(0, MAX_TEXT) || "…";
}

function parseAction(value, method, field, declared) {
  if (value === undefined || value === null) return undefined;
  if (!isSurfaceObject(value)) throw surfaceFail(method, `${field} must be an object with label and command`);
  const label = requiredText(value.label, method, `${field}.label`, MAX_LABEL);
  const command = checkCommand(value.command, method, `${field}.command`, declared);
  if (!command) throw surfaceFail(method, `${field}.command is required`);
  const icon = value.icon === undefined || value.icon === null ? undefined : value.icon;
  if (icon !== undefined && (typeof icon !== "string" || !SURFACE_ACTION_ICONS.includes(icon))) {
    throw surfaceFail(method, `${field}.icon must be one of ${SURFACE_ACTION_ICONS.join(", ")}`);
  }
  return { label, command, ...(icon ? { icon } : {}) };
}

function parseChips(value, method) {
  if (value === undefined || value === null) return undefined;
  const tokens = Array.isArray(value)
    ? value.map((item, at) => requiredText(item, method, `chips[${at}]`, 48))
    : typeof value === "string"
      ? value.trim().split(/\s+/).filter(Boolean)
      : null;
  if (tokens === null) throw surfaceFail(method, "chips must be a string or string array");
  const joined = tokens.slice(0, 8).join(" ").slice(0, 120);
  return joined || undefined;
}

export function parseHoverCardInput(
  params,
  { plugin, declared = null, elevatedAllowed = false, demoted = false, at } = {},
) {
  if (!isSurfaceObject(params)) throw surfaceFail("setHoverCard", "params must be an object");
  const title = requiredText(params.title, "setHoverCard", "title", MAX_TITLE);
  const subtitle = optionalText(params.subtitle, "setHoverCard", "subtitle", MAX_SUBTITLE) ?? "";
  const badge = optionalText(params.badge, "setHoverCard", "badge", MAX_BADGE);
  const category = params.category === undefined ? "plugin" : params.category;
  if (typeof category !== "string") {
    throw surfaceFail("setHoverCard", 'category must be "plugin" or "plugin:<slug>"');
  }
  if (SURFACE_BUILTIN_HOVER_CATEGORIES.includes(category)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setHoverCard: category ${JSON.stringify(category)} is reserved for Fuyu built-in cards`,
    );
  }
  if (!CUSTOM_PLUGIN_CATEGORY_RE.test(category)) {
    throw surfaceFail("setHoverCard", 'category must be "plugin" or "plugin:<slug>"');
  }
  const cover = parseCoverUrl(params.cover, "setHoverCard", plugin, declared);
  const chips = parseChips(params.chips, "setHoverCard");
  if (params.urgent !== undefined && typeof params.urgent !== "boolean") {
    throw surfaceFail("setHoverCard", "urgent must be a boolean");
  }
  const urgentDeclared = hasSurfacePermission(declared, ELEVATED_PERMISSION);
  const urgent = params.urgent === true && urgentDeclared && elevatedAllowed && !demoted;
  const action = parseAction(params.action, "setHoverCard", "action", declared);
  const secondaryAction = parseAction(params.secondaryAction, "setHoverCard", "secondaryAction", declared);
  const ttlMs = urgent
    ? parseTtl(params.ttlMs, "setHoverCard", MIN_LINE_TTL_MS, MAX_URGENT_HOVER_CARD_TTL_MS, DEFAULT_URGENT_HOVER_CARD_TTL_MS)
    : parseTtl(params.ttlMs, "setHoverCard", MIN_LINE_TTL_MS, MAX_LINE_TTL_MS, null);
  return {
    ttlMs,
    ...(params.urgent === true && !urgentDeclared ? { urgentReason: "permission-undeclared" } : {}),
    state: {
      title,
      subtitle,
      ...(badge ? { badge } : {}),
      category,
      ...(cover ? { cover } : {}),
      ...(chips ? { chips } : {}),
      urgent,
      ...(action ? { action } : {}),
      ...(secondaryAction ? { secondaryAction } : {}),
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function hasSurfacePermission(declared, permission) {
  return Array.isArray(declared?.permissions) && declared.permissions.includes(permission);
}

export function requireSurfacePermission(declared, permission, method) {
  if (!hasSurfacePermission(declared, permission)) {
    throw serviceError(
      "permission-undeclared",
      `${SURFACE_SERVICE_NAME} ${method}: requires "${permission}" in fuyu.permissions`,
      { service: SURFACE_SERVICE_NAME, permission },
    );
  }
}
