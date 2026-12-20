import { serviceError } from "../host/services.mjs";
import { SURFACE_GLOW_TONES, SURFACE_SERVICE_NAME, isSurfaceObject, surfaceFail } from "./islandSurfaceCommon.mjs";
import { checkCommand, hasSurfacePermission, optionalText, parseTtl, requireSurfacePermission, requiredText } from "./islandSurfaceMedia.mjs";

export const SURFACE_BANNER_GROWS = Object.freeze(["compact", "medium", "large"]);
export const SURFACE_BANNER_GROW_SIZE = Object.freeze({
  compact: null,
  medium: Object.freeze({ width: 80, height: 56 }),
  large: Object.freeze({ width: 140, height: 84 }),
});
export const SURFACE_BANNER_ACTION_TONES = Object.freeze(["default", "primary", "danger"]);
export const SURFACE_STATUS_STATES = Object.freeze(["idle", "running", "waiting", "attention"]);
export const SURFACE_STATUS_TIER = Object.freeze({ idle: 1, running: 2, waiting: 3, attention: 3 });
export const SURFACE_STATUS_PRIORITY = Object.freeze({ idle: 10, running: 50, waiting: 68, attention: 70 });
export const SURFACE_URGENT_PAGE_PERMISSION = "island:surface-urgent-page";
export const SURFACE_STATUS_PERMISSION = "island:surface-status";
export const SURFACE_ELEVATED_PERMISSION = "island:surface-elevated";

export const SURFACE_FORBIDDEN_INTERRUPT_ICONS = Object.freeze([
  "volume",
  "volume-2",
  "volume-x",
  "mute",
  "brightness",
  "lock",
  "unlock",
  "caps-lock",
  "battery",
  "battery-low",
  "bluetooth",
  "wifi",
  "mic",
  "microphone",
  "camera",
  "bell",
  "calendar",
  "music",
  "bot",
  "agent",
  "message",
  "mail",
]);

const FORBIDDEN_INTERRUPT_ICON_SET = new Set(SURFACE_FORBIDDEN_INTERRUPT_ICONS);

export const MIN_BANNER_TTL_MS = 1_000;
export const DEFAULT_BANNER_TTL_MS = 5_000;
export const MAX_BANNER_TTL_MS = 15_000;
export const MIN_WINGS_TTL_MS = 300;
export const DEFAULT_WINGS_TTL_MS = 1_500;
export const MAX_WINGS_TTL_MS = 2_000;
export const ISLAND_SURFACE_WINGS_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS = 10_000;
export const MIN_PAGE_REQUEST_TTL_MS = 1_000;
export const DEFAULT_PAGE_REQUEST_TTL_MS = 10_000;
export const MAX_PAGE_REQUEST_TTL_MS = 30_000;
export const MIN_STATUS_TTL_MS = 1_000;
export const DEFAULT_STATUS_TTL_MS = 60_000;
export const MAX_STATUS_TTL_MS = 300_000;
export const MAX_BANNER_ACTIONS = 2;
export const MAX_STATUS_PRIORITY = 79;

const ICON_TOKEN = /^[a-z0-9-]{1,32}$/i;
const PAGE_ID_TOKEN = /^[a-zA-Z0-9._:-]{1,64}$/;
const MAX_BANNER_TITLE = 64;
const MAX_BANNER_BODY = 140;
const MAX_ACTION_LABEL = 24;
const MAX_WING_TEXT = 16;
const MAX_WING_LABEL = 48;
const MAX_REASON = 64;
const MAX_STATUS_LABEL = 48;

export const INTERRUPT_BUILTIN_PAGES = Object.freeze([
  "settings",
  "todo",
  "calendar",
  "music",
  "clipboard",
  "shelf",
  "file-shelf",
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

const INTERRUPT_BUILTIN_PAGE_SET = new Set(INTERRUPT_BUILTIN_PAGES);

export function pageOwnedByOtherPlugin(allPluginPages, plugin, page) {
  if (!allPluginPages || typeof allPluginPages !== "object") return false;
  for (const [owner, pages] of Object.entries(allPluginPages)) {
    if (owner !== plugin && Array.isArray(pages) && pages.includes(page)) return true;
  }
  return false;
}

function parseOptionalIcon(value, method, field) {
  const icon = optionalText(value, method, field, 32);
  if (icon === undefined) return undefined;
  if (!ICON_TOKEN.test(icon)) {
    throw surfaceFail(method, `${field} must be 1-32 letters, digits or '-'`);
  }
  if (FORBIDDEN_INTERRUPT_ICON_SET.has(icon.toLowerCase())) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} ${method}: ${field} ${JSON.stringify(icon)} is reserved for Fuyu built-in indicators`,
    );
  }
  return icon;
}

function rejectBuiltinCategory(params, method) {
  if (params.category !== undefined && params.category !== null) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} ${method}: category cannot be customized; plugin interrupts always show plugin origin`,
    );
  }
}

function parseOptionalTone(value, method, field, fallback = undefined) {
  if (value === undefined || value === null) return fallback;
  if (typeof value !== "string" || !SURFACE_GLOW_TONES.includes(value)) {
    throw surfaceFail(method, `${field} must be one of ${SURFACE_GLOW_TONES.join(", ")}`);
  }
  return value;
}

function parseBannerActions(value, declared) {
  if (value === undefined || value === null) return [];
  if (!Array.isArray(value)) throw surfaceFail("showBanner", "actions must be an array");
  if (value.length > MAX_BANNER_ACTIONS) {
    throw surfaceFail("showBanner", `actions accepts at most ${MAX_BANNER_ACTIONS} buttons`);
  }
  return value.map((item, index) => {
    const field = `actions[${index}]`;
    if (!isSurfaceObject(item)) throw surfaceFail("showBanner", `${field} must be an object with label and command`);
    const label = requiredText(item.label, "showBanner", `${field}.label`, MAX_ACTION_LABEL);
    const command = checkCommand(item.command, "showBanner", `${field}.command`, declared);
    if (!command) throw surfaceFail("showBanner", `${field}.command is required`);
    const id = optionalText(item.id, "showBanner", `${field}.id`, 32) ?? `${index}`;
    const tone = item.tone === undefined || item.tone === null ? "default" : item.tone;
    if (typeof tone !== "string" || !SURFACE_BANNER_ACTION_TONES.includes(tone)) {
      throw surfaceFail("showBanner", `${field}.tone must be one of ${SURFACE_BANNER_ACTION_TONES.join(", ")}`);
    }
    return { id, label, command, tone };
  });
}

export function parseBannerInput(params, { declared = null, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("showBanner", "params must be an object");
  rejectBuiltinCategory(params, "showBanner");
  const title = requiredText(params.title, "showBanner", "title", MAX_BANNER_TITLE);
  const body = optionalText(params.body, "showBanner", "body", MAX_BANNER_BODY);
  const icon = parseOptionalIcon(params.icon, "showBanner", "icon");
  const tone = parseOptionalTone(params.tone, "showBanner", "tone", "accent");
  const grow = params.grow === undefined || params.grow === null ? "compact" : params.grow;
  if (typeof grow !== "string" || !SURFACE_BANNER_GROWS.includes(grow)) {
    throw surfaceFail("showBanner", `grow must be one of ${SURFACE_BANNER_GROWS.join(", ")}`);
  }
  const actions = parseBannerActions(params.actions, declared);
  const ttlMs = parseTtl(params.ttlMs, "showBanner", MIN_BANNER_TTL_MS, MAX_BANNER_TTL_MS, DEFAULT_BANNER_TTL_MS);
  const id = optionalText(params.id, "showBanner", "id", 48) ?? `banner-${at}`;
  return {
    ttlMs,
    state: {
      id,
      title,
      ...(body ? { body } : {}),
      ...(icon ? { icon } : {}),
      tone,
      grow,
      actions,
      updatedAt: at,
      expiresAt: at + ttlMs,
    },
  };
}

function parseWingSlot(value, field) {
  if (value === undefined || value === null) return undefined;
  if (!isSurfaceObject(value)) throw surfaceFail("flashWings", `${field} must be an object`);
  const icon = parseOptionalIcon(value.icon, "flashWings", `${field}.icon`);
  const text = optionalText(value.text, "flashWings", `${field}.text`, MAX_WING_TEXT);
  if (!icon && !text) throw surfaceFail("flashWings", `${field} must provide icon or text`);
  const tone = parseOptionalTone(value.tone, "flashWings", `${field}.tone`);
  return {
    ...(icon ? { icon } : {}),
    ...(text ? { text } : {}),
    ...(tone ? { tone } : {}),
  };
}

export function parseWingsInput(params, { at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("flashWings", "params must be an object");
  rejectBuiltinCategory(params, "flashWings");
  const left = parseWingSlot(params.left, "left");
  const right = parseWingSlot(params.right, "right");
  if (!left && !right) throw surfaceFail("flashWings", "needs at least left or right wing content");
  const label = optionalText(params.label, "flashWings", "label", MAX_WING_LABEL);
  const ttlMs = parseTtl(params.ttlMs, "flashWings", MIN_WINGS_TTL_MS, MAX_WINGS_TTL_MS, DEFAULT_WINGS_TTL_MS);
  return {
    ttlMs,
    state: {
      ...(left ? { left } : {}),
      ...(right ? { right } : {}),
      ...(label ? { label } : {}),
      updatedAt: at,
      expiresAt: at + ttlMs,
    },
  };
}

export function parsePageRequestInput(
  params,
  { declared = null, ownedPages = null, allPluginPages = null, plugin = "", at } = {},
) {
  if (params !== undefined && params !== null && !isSurfaceObject(params)) {
    throw surfaceFail("requestPage", "params must be an object");
  }
  const rawPage = optionalText(params?.page, "requestPage", "page", 64);
  if (rawPage !== undefined && !PAGE_ID_TOKEN.test(rawPage)) {
    throw surfaceFail("requestPage", "page must be 1-64 letters, digits, '.', '_', ':' or '-'");
  }
  if (params?.urgent !== undefined && typeof params.urgent !== "boolean") {
    throw surfaceFail("requestPage", "urgent must be a boolean");
  }
  const urgent = params?.urgent === true;
  if (urgent) requireSurfacePermission(declared, SURFACE_URGENT_PAGE_PERMISSION, "requestPage");
  if (declared && Array.isArray(declared.slots) && !declared.slots.includes("island.page/v1")) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} requestPage: plugin ${plugin} does not declare "island.page/v1" in fuyu.slots`,
    );
  }
  if (rawPage && INTERRUPT_BUILTIN_PAGE_SET.has(rawPage)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} requestPage: page ${JSON.stringify(rawPage)} belongs to Fuyu and cannot be opened by ${plugin}`,
    );
  }
  if (rawPage && pageOwnedByOtherPlugin(allPluginPages, plugin, rawPage)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} requestPage: page ${JSON.stringify(rawPage)} is owned by another plugin`,
    );
  }
  if (rawPage && declared && Array.isArray(declared.pages) && !declared.pages.includes(rawPage)) {
    throw serviceError(
      "forbidden",
      `${SURFACE_SERVICE_NAME} requestPage: page ${JSON.stringify(rawPage)} is not declared by ${plugin}`,
    );
  }
  let page = rawPage;
  let pending = false;
  if (Array.isArray(ownedPages)) {
    if (ownedPages.length === 0) {
      throw serviceError(
        "forbidden",
        `${SURFACE_SERVICE_NAME} requestPage: ${plugin} owns no registered island.page/v1 page`,
      );
    }
    if (page && !ownedPages.includes(page)) {
      throw serviceError(
        "forbidden",
        `${SURFACE_SERVICE_NAME} requestPage: page ${JSON.stringify(page)} is not owned by ${plugin}`,
      );
    }
    page ??= ownedPages[0];
  } else {
    pending = true;
  }
  if (!page) {
    throw surfaceFail("requestPage", "page is required when owned pages have not yet synced");
  }
  const reason = optionalText(params?.reason, "requestPage", "reason", MAX_REASON);
  const ttlMs = parseTtl(
    params?.ttlMs,
    "requestPage",
    MIN_PAGE_REQUEST_TTL_MS,
    MAX_PAGE_REQUEST_TTL_MS,
    DEFAULT_PAGE_REQUEST_TTL_MS,
  );
  return {
    ttlMs,
    pending,
    state: {
      page,
      urgent,
      ...(pending ? { pending: true } : {}),
      ...(reason ? { reason } : {}),
      updatedAt: at,
      expiresAt: at + ttlMs,
    },
  };
}

export function parseStatusInput(params, { declared = null, elevatedAllowed = false, demoted = false, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setStatus", "params must be an object");
  requireSurfacePermission(declared, SURFACE_STATUS_PERMISSION, "setStatus");
  if (typeof params.state !== "string" || !SURFACE_STATUS_STATES.includes(params.state)) {
    throw surfaceFail("setStatus", `state must be one of ${SURFACE_STATUS_STATES.join(", ")}`);
  }
  const label = requiredText(params.label, "setStatus", "label", MAX_STATUS_LABEL);
  if (params.priority !== undefined && (typeof params.priority !== "number" || !Number.isFinite(params.priority))) {
    throw surfaceFail("setStatus", "priority must be a finite number");
  }
  if (params.blink !== undefined && typeof params.blink !== "boolean") {
    throw surfaceFail("setStatus", "blink must be a boolean");
  }
  const elevatedDeclared = hasSurfacePermission(declared, SURFACE_ELEVATED_PERMISSION);
  const blink = params.blink === true && elevatedDeclared && elevatedAllowed && !demoted;
  const fallbackPriority = SURFACE_STATUS_PRIORITY[params.state];
  const rawPriority = params.priority !== undefined ? params.priority : fallbackPriority;
  const priority = Math.min(MAX_STATUS_PRIORITY, Math.max(1, Math.round(rawPriority)));
  const ttlMs = parseTtl(params.ttlMs, "setStatus", MIN_STATUS_TTL_MS, MAX_STATUS_TTL_MS, DEFAULT_STATUS_TTL_MS);
  return {
    ttlMs,
    ...(params.blink === true && !elevatedDeclared ? { blinkReason: "permission-undeclared" } : {}),
    state: {
      state: params.state,
      label,
      priority,
      blink,
      claimedAt: at,
      updatedAt: at,
      expiresAt: at + ttlMs,
    },
  };
}

export function compareStatusCandidates(a, b) {
  const tierDelta = (SURFACE_STATUS_TIER[a.state] ?? 0) - (SURFACE_STATUS_TIER[b.state] ?? 0);
  if (tierDelta !== 0) return tierDelta;
  const priorityDelta = (a.priority ?? 0) - (b.priority ?? 0);
  if (priorityDelta !== 0) return priorityDelta;
  return (b.claimedAt ?? b.updatedAt ?? 0) - (a.claimedAt ?? a.updatedAt ?? 0);
}

export function pickWinningStatus(entries, at) {
  let best = null;
  for (const [plugin, entry] of entries) {
    const status = entry?.status;
    if (!status) continue;
    if (status.expiresAt !== null && status.expiresAt !== undefined && status.expiresAt <= at) continue;
    const candidate = { plugin, ...status };
    if (!best || compareStatusCandidates(candidate, best) > 0) best = candidate;
  }
  return best;
}
