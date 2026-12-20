import { serviceError } from "../host/services.mjs";
import {
  SURFACE_GLOW_TONES,
  SURFACE_SERVICE_NAME,
  isSurfaceObject,
  surfaceFail,
  surfacePluginCaller,
} from "./islandSurfaceCommon.mjs";
import { checkCommand, optionalText, parseTtl, requiredText } from "./islandSurfaceMedia.mjs";

export const SURFACE_SIDE_ROW_HEIGHT = 28;
export const MAX_TRAIL_LABEL = 24;
export const MAX_SIDE_ROW_TEXT = 12;
export const MAX_SIDE_ROW_LABEL = 40;
export const MAX_BADGE_TEXT = 6;
export const MAX_BADGE_LABEL = 40;
export const DEFAULT_TINT_STRENGTH = 0.24;

const ICON_TOKEN = /^[a-z0-9-]{1,32}$/i;
const SHORT_HEX_RE = /^#([0-9a-f]{3})$/i;
const FULL_HEX_RE = /^#([0-9a-f]{6})$/i;
const MIN_AMBIENT_TTL_MS = 1_000;
const MAX_AMBIENT_TTL_MS = 3_600_000;
const FORBIDDEN_TINT_FIELDS = Object.freeze(["className", "classNames", "vars", "style", "css", "variables"]);

export const SURFACE_BUILTIN_PAGE_IDS = Object.freeze([
  "settings",
  "todo",
  "calendar",
  "music",
  "clipboard",
  "shelf",
  "screenshots",
  "timer",
  "qq",
  "wechat",
  "agents",
  "translation",
  "fuyu",
  "search",
  "ask",
  "actions",
  "mail",
  "messages",
]);

function parseIcon(value, method) {
  const icon = requiredText(value, method, "icon", 32);
  if (!ICON_TOKEN.test(icon)) throw surfaceFail(method, "icon must be 1-32 letters, digits or '-'");
  return icon;
}

function parseOptionalTone(value, method) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string" || !SURFACE_GLOW_TONES.includes(value)) {
    throw surfaceFail(method, `tone must be one of ${SURFACE_GLOW_TONES.join(", ")}`);
  }
  return value;
}

export function normalizeHexTint(value, method = "setTint") {
  if (typeof value !== "string") throw surfaceFail(method, "color must be a #RGB or #RRGGBB hex string");
  const trimmed = value.trim();
  const shortMatch = SHORT_HEX_RE.exec(trimmed);
  if (shortMatch) {
    const [r, g, b] = shortMatch[1].toLowerCase().split("");
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  if (FULL_HEX_RE.test(trimmed)) return trimmed.toLowerCase();
  throw surfaceFail(method, "color must be a strict #RGB or #RRGGBB hex string");
}

export function parseTrailInput(params, { declared = null, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setTrail", "params must be an object");
  const icon = parseIcon(params.icon, "setTrail");
  const label = requiredText(params.label, "setTrail", "label", MAX_TRAIL_LABEL);
  const command = checkCommand(params.command, "setTrail", "command", declared);
  if (!command) throw surfaceFail("setTrail", "command is required");
  const tone = parseOptionalTone(params.tone, "setTrail");
  const ttlMs = parseTtl(params.ttlMs, "setTrail", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      icon,
      label,
      command,
      ...(tone ? { tone } : {}),
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function parseSideRowInput(params, { declared = null, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setSideRow", "params must be an object");
  const icon = parseIcon(params.icon, "setSideRow");
  const text = requiredText(params.text, "setSideRow", "text", MAX_SIDE_ROW_TEXT);
  const label = optionalText(params.label, "setSideRow", "label", MAX_SIDE_ROW_LABEL);
  const command = checkCommand(params.command, "setSideRow", "command", declared);
  const tone = parseOptionalTone(params.tone, "setSideRow");
  const ttlMs = parseTtl(params.ttlMs, "setSideRow", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      icon,
      text,
      ...(label ? { label } : {}),
      ...(command ? { command } : {}),
      ...(tone ? { tone } : {}),
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function parseBadgeInput(params, { plugin, declared = null, ownedPages = null, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setBadge", "params must be an object");
  const page = requiredText(params.page, "setBadge", "page", 80);
  if (declared && Array.isArray(declared.slots) && !declared.slots.includes("island.page/v1")) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setBadge: plugin ${plugin} does not declare "island.page/v1" in fuyu.slots`,
    );
  }
  if (SURFACE_BUILTIN_PAGE_IDS.includes(page)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setBadge: page ${JSON.stringify(page)} is a built-in island page and cannot be badged by a plugin`,
    );
  }
  if (Array.isArray(ownedPages) && !ownedPages.includes(page)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setBadge: page ${JSON.stringify(page)} is not owned by ${plugin}`,
    );
  }
  const text = optionalText(params.text, "setBadge", "text", MAX_BADGE_TEXT);
  const label = optionalText(params.label, "setBadge", "label", MAX_BADGE_LABEL);
  const tone = parseOptionalTone(params.tone, "setBadge");
  const ttlMs = parseTtl(params.ttlMs, "setBadge", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      page,
      ...(text ? { text } : {}),
      ...(label ? { label } : {}),
      ...(tone ? { tone } : {}),
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function parseTintInput(params, { at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setTint", "params must be an object");
  for (const field of FORBIDDEN_TINT_FIELDS) {
    if (params[field] !== undefined) {
      throw serviceError(
        "forbidden",
        `${SURFACE_SERVICE_NAME} setTint: raw CSS field ${JSON.stringify(field)} is forbidden; pass only a single hex color and optional strength`,
      );
    }
  }
  const color = normalizeHexTint(params.color, "setTint");
  let strength = DEFAULT_TINT_STRENGTH;
  if (params.strength !== undefined && params.strength !== null) {
    if (typeof params.strength !== "number" || !Number.isFinite(params.strength) || params.strength < 0 || params.strength > 1) {
      throw surfaceFail("setTint", "strength must be a finite number between 0 and 1");
    }
    strength = Math.round(params.strength * 1000) / 1000;
  }
  const ttlMs = parseTtl(params.ttlMs, "setTint", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      color,
      strength,
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function setSurfaceTrail(surface, params, caller) {
  const plugin = surfacePluginCaller("setTrail", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setTrail");
  const parsed = parseTrailInput(params, { declared: surface.declaredOf(plugin), at });
  entry.trail = parsed.state;
  surface.scheduleExpiry(entry, "trail", parsed.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    icon: parsed.state.icon,
    label: parsed.state.label,
    command: parsed.state.command,
    ...(parsed.state.tone ? { tone: parsed.state.tone } : {}),
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceSideRow(surface, params, caller) {
  const plugin = surfacePluginCaller("setSideRow", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setSideRow");
  const parsed = parseSideRowInput(params, { declared: surface.declaredOf(plugin), at });
  entry.sideRow = parsed.state;
  surface.scheduleExpiry(entry, "sideRow", parsed.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    icon: parsed.state.icon,
    text: parsed.state.text,
    ...(parsed.state.label ? { label: parsed.state.label } : {}),
    ...(parsed.state.command ? { command: parsed.state.command } : {}),
    ...(parsed.state.tone ? { tone: parsed.state.tone } : {}),
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceBadge(surface, params, caller) {
  const plugin = surfacePluginCaller("setBadge", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setBadge");
  const parsed = parseBadgeInput(params, {
    plugin,
    declared: surface.declaredOf(plugin),
    ownedPages: surface.ownedPagesOf(plugin),
    at,
  });
  entry.badge = parsed.state;
  surface.scheduleExpiry(entry, "badge", parsed.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    page: parsed.state.page,
    ...(parsed.state.text ? { text: parsed.state.text } : {}),
    ...(parsed.state.label ? { label: parsed.state.label } : {}),
    ...(parsed.state.tone ? { tone: parsed.state.tone } : {}),
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceTint(surface, params, caller) {
  const plugin = surfacePluginCaller("setTint", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setTint");
  const parsed = parseTintInput(params, { at });
  entry.tint = parsed.state;
  surface.scheduleExpiry(entry, "tint", parsed.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    color: parsed.state.color,
    strength: parsed.state.strength,
    expiresAt: parsed.state.expiresAt,
  };
}
