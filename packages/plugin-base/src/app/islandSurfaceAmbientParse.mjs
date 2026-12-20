import { serviceError } from "../host/services.mjs";
import { effectiveLane } from "./islandSurfaceArbitration.mjs";
import {
  SURFACE_GLOW_TONES,
  SURFACE_SERVICE_NAME,
  isSurfaceObject,
  surfaceFail,
} from "./islandSurfaceCommon.mjs";
import { checkCommand, optionalText, parseTtl, requireSurfacePermission, requiredText } from "./islandSurfaceMedia.mjs";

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
const AMBIENT_LANES = Object.freeze(["background", "active", "elevated"]);
const ELEVATED_PERMISSION = "island:surface-elevated";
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

function parseAmbientLane(value, method, { declared = null, elevatedAllowed = false, demoted = false } = {}) {
  const requested = value === undefined || value === null ? "active" : value;
  if (requested === "privacy") {
    throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} ${method}: the "privacy" lane is reserved for Fuyu system indicators`);
  }
  if (typeof requested !== "string" || !AMBIENT_LANES.includes(requested)) {
    throw surfaceFail(method, `lane must be one of ${AMBIENT_LANES.join(", ")}`);
  }
  if (requested === "elevated") requireSurfacePermission(declared, ELEVATED_PERMISSION, method);
  return effectiveLane(requested, { elevatedAllowed, demoted });
}

export function ownedByOtherPlugin(allOwnedPages, plugin, page) {
  if (!allOwnedPages || typeof allOwnedPages !== "object") return false;
  for (const [owner, pages] of Object.entries(allOwnedPages)) {
    if (owner !== plugin && Array.isArray(pages) && pages.includes(page)) return true;
  }
  return false;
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

export function parseTrailInput(params, { declared = null, elevatedAllowed = false, demoted = false, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setTrail", "params must be an object");
  const icon = parseIcon(params.icon, "setTrail");
  const label = requiredText(params.label, "setTrail", "label", MAX_TRAIL_LABEL);
  const command = checkCommand(params.command, "setTrail", "command", declared);
  if (!command) throw surfaceFail("setTrail", "command is required");
  const tone = parseOptionalTone(params.tone, "setTrail");
  const lane = parseAmbientLane(params.lane, "setTrail", { declared, elevatedAllowed, demoted });
  const ttlMs = parseTtl(params.ttlMs, "setTrail", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      icon,
      label,
      command,
      lane,
      ...(tone ? { tone } : {}),
      claimedAt: at,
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

export function parseBadgeInput(params, { plugin, declared = null, ownedPages = null, allOwnedPages = null, at } = {}) {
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
  if (ownedByOtherPlugin(allOwnedPages, plugin, page)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setBadge: page ${JSON.stringify(page)} is owned by another plugin`,
    );
  }
  if (declared && Array.isArray(declared.pages) && !declared.pages.includes(page)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} setBadge: page ${JSON.stringify(page)} is not declared by ${plugin}`,
    );
  }
  let pending = false;
  if (Array.isArray(ownedPages)) {
    if (!ownedPages.includes(page)) {
      throw serviceError(
        "forbidden",
        `${SURFACE_SERVICE_NAME} setBadge: page ${JSON.stringify(page)} is not owned by ${plugin}`,
      );
    }
  } else if (allOwnedPages !== null) {
    pending = true;
  }
  const text = optionalText(params.text, "setBadge", "text", MAX_BADGE_TEXT);
  const label = optionalText(params.label, "setBadge", "label", MAX_BADGE_LABEL);
  const tone = parseOptionalTone(params.tone, "setBadge");
  const ttlMs = parseTtl(params.ttlMs, "setBadge", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    pending,
    state: {
      page,
      ...(text ? { text } : {}),
      ...(label ? { label } : {}),
      ...(tone ? { tone } : {}),
      ...(pending ? { pending: true } : {}),
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}

export function parseTintInput(params, { declared = null, elevatedAllowed = false, demoted = false, at } = {}) {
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
  const lane = parseAmbientLane(params.lane, "setTint", { declared, elevatedAllowed, demoted });
  const ttlMs = parseTtl(params.ttlMs, "setTint", MIN_AMBIENT_TTL_MS, MAX_AMBIENT_TTL_MS, null);
  return {
    ttlMs,
    state: {
      color,
      strength,
      lane,
      claimedAt: at,
      updatedAt: at,
      expiresAt: ttlMs === null ? null : at + ttlMs,
    },
  };
}
