import { PEER_WINDOW } from "../protocol.mjs";
import { serviceError } from "../host/services.mjs";

export const SURFACE_SERVICE_NAME = "island.surface/v1";
export const SURFACE_LEVELS = Object.freeze(["ambient", "active", "urgent"]);
export const SURFACE_GLOW_TONES = Object.freeze(["accent", "success", "warning", "danger", "info"]);
export const SURFACE_KINDS = Object.freeze(["line", "glow", "progress", "hoverCard", "reveal"]);
export const SURFACE_ACTION_ICONS = Object.freeze(["play", "pause", "next", "open"]);
export const SURFACE_LINE_PRIORITY = Object.freeze({ ambient: 25, active: 32, urgent: 48 });
export const SURFACE_GLOW_PRIORITY = Object.freeze({ steady: 35, pulse: 42 });

const ICON_TOKEN = /^[a-z0-9-]{1,32}$/i;
const MAX_TEXT = 64;
const MAX_TITLE = 80;
const MAX_SUBTITLE = 120;
const MAX_BADGE = 24;
const MAX_LABEL = 24;
const MAX_PROGRESS_LABEL = 40;
const MAX_REASON = 64;
const MAX_HOLD_MS = 10_000;
const DEFAULT_HOLD_MS = 4_000;
const MIN_LINE_TTL_MS = 1_000;
const MAX_LINE_TTL_MS = 3_600_000;
const MIN_GLOW_TTL_MS = 500;
const MAX_GLOW_TTL_MS = 300_000;

export const isSurfaceObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
export const surfaceFail = (method, message) => serviceError("bad-params", `${SURFACE_SERVICE_NAME} ${method}: ${message}`);

export function checkSurfaceRestricted(method, caller) {
  if (caller?.window === PEER_WINDOW) {
    throw serviceError(
      "restricted",
      `${SURFACE_SERVICE_NAME} ${method}: a plugin installed by hand cannot use ${SURFACE_SERVICE_NAME}; install it from the market or trust it on the plugins page`,
      { service: SURFACE_SERVICE_NAME },
    );
  }
}

export function surfacePluginCaller(method, caller) {
  checkSurfaceRestricted(method, caller);
  if (typeof caller?.plugin !== "string" || !caller.plugin) {
    throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} ${method}: needs a calling plugin`);
  }
  return caller.plugin;
}

function requiredText(value, method, field, max) {
  if (typeof value !== "string") throw surfaceFail(method, `${field} must be a string`);
  const trimmed = value.trim();
  if (!trimmed) throw surfaceFail(method, `${field} must not be empty`);
  return trimmed.slice(0, max);
}

function optionalText(value, method, field, max) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string") throw surfaceFail(method, `${field} must be a string`);
  const trimmed = value.trim();
  return trimmed ? trimmed.slice(0, max) : undefined;
}

function optionalTtl(value, method, min, max) {
  if (value === undefined || value === null) return null;
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    throw surfaceFail(method, "ttlMs must be a positive number");
  }
  return Math.min(max, Math.max(min, Math.round(value)));
}

function checkCommand(value, method, field, declared) {
  if (value === undefined || value === null) return undefined;
  const command = requiredText(value, method, field, 80);
  if (declared && !declared.commands?.includes(command)) {
    throw surfaceFail(method, `${field} names ${JSON.stringify(command)}, which is not declared under fuyu.commands`);
  }
  return command;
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

export function parseLineInput(params, declared, at) {
  if (!isSurfaceObject(params)) throw surfaceFail("setLine", "params must be an object");
  const text = requiredText(params.text, "setLine", "text", MAX_TEXT);
  const icon = optionalText(params.icon, "setLine", "icon", 32);
  if (icon !== undefined && !ICON_TOKEN.test(icon)) throw surfaceFail("setLine", "icon must be 1-32 letters, digits or '-'");
  const command = checkCommand(params.command, "setLine", "command", declared);
  const level = params.level === undefined ? "active" : params.level;
  if (typeof level !== "string" || !SURFACE_LEVELS.includes(level)) {
    throw surfaceFail("setLine", `level must be one of ${SURFACE_LEVELS.join(", ")}`);
  }
  const ttlMs = optionalTtl(params.ttlMs, "setLine", MIN_LINE_TTL_MS, MAX_LINE_TTL_MS);
  const priority = SURFACE_LINE_PRIORITY[level];
  const expiresAt = ttlMs === null ? null : at + ttlMs;
  return {
    ttlMs,
    state: {
      text,
      ...(icon ? { icon } : {}),
      ...(command ? { command } : {}),
      level,
      priority,
      updatedAt: at,
      expiresAt,
    },
  };
}

export function parseGlowInput(params, at) {
  if (!isSurfaceObject(params)) throw surfaceFail("setGlow", "params must be an object");
  if (typeof params.tone !== "string" || !SURFACE_GLOW_TONES.includes(params.tone)) {
    throw surfaceFail("setGlow", `tone must be one of ${SURFACE_GLOW_TONES.join(", ")}`);
  }
  if (params.pulse !== undefined && typeof params.pulse !== "boolean") {
    throw surfaceFail("setGlow", "pulse must be a boolean");
  }
  const pulse = params.pulse === true;
  const ttlMs = optionalTtl(params.ttlMs, "setGlow", MIN_GLOW_TTL_MS, MAX_GLOW_TTL_MS);
  const priority = pulse ? SURFACE_GLOW_PRIORITY.pulse : SURFACE_GLOW_PRIORITY.steady;
  const expiresAt = ttlMs === null ? null : at + ttlMs;
  return { ttlMs, state: { tone: params.tone, pulse, priority, updatedAt: at, expiresAt } };
}

export function parseProgressInput(params, at) {
  if (!isSurfaceObject(params)) throw surfaceFail("setProgress", "params must be an object");
  const hasValue = params.value !== undefined && params.value !== null;
  const hasTimed = params.startedAt !== undefined || params.durationMs !== undefined;
  if (!hasValue && !hasTimed) throw surfaceFail("setProgress", "needs either value (0..1) or startedAt + durationMs");
  const label = optionalText(params.label, "setProgress", "label", MAX_PROGRESS_LABEL);
  if (hasTimed) {
    if (typeof params.startedAt !== "number" || !Number.isFinite(params.startedAt) || params.startedAt < 0) {
      throw surfaceFail("setProgress", "startedAt must be a non-negative finite number");
    }
    if (typeof params.durationMs !== "number" || !Number.isFinite(params.durationMs) || params.durationMs <= 0) {
      throw surfaceFail("setProgress", "durationMs must be a positive finite number");
    }
    return { startedAt: params.startedAt, durationMs: params.durationMs, ...(label ? { label } : {}), updatedAt: at };
  }
  if (typeof params.value !== "number" || !Number.isFinite(params.value) || params.value < 0 || params.value > 1) {
    throw surfaceFail("setProgress", "value must be a finite number between 0 and 1");
  }
  return { value: params.value, ...(label ? { label } : {}), updatedAt: at };
}

export function parseHoverCardInput(params, declared, at) {
  if (!isSurfaceObject(params)) throw surfaceFail("setHoverCard", "params must be an object");
  const title = requiredText(params.title, "setHoverCard", "title", MAX_TITLE);
  const subtitle = optionalText(params.subtitle, "setHoverCard", "subtitle", MAX_SUBTITLE) ?? "";
  const badge = optionalText(params.badge, "setHoverCard", "badge", MAX_BADGE);
  const chips = parseChips(params.chips, "setHoverCard");
  if (params.urgent !== undefined && typeof params.urgent !== "boolean") {
    throw surfaceFail("setHoverCard", "urgent must be a boolean");
  }
  const action = parseAction(params.action, "setHoverCard", "action", declared);
  const secondaryAction = parseAction(params.secondaryAction, "setHoverCard", "secondaryAction", declared);
  return {
    title,
    subtitle,
    ...(badge ? { badge } : {}),
    ...(chips ? { chips } : {}),
    urgent: params.urgent === true,
    ...(action ? { action } : {}),
    ...(secondaryAction ? { secondaryAction } : {}),
    updatedAt: at,
  };
}

export function parseRevealInput(params) {
  if (params !== undefined && params !== null && !isSurfaceObject(params)) {
    throw surfaceFail("requestReveal", "params must be an object");
  }
  const reason = optionalText(params?.reason, "requestReveal", "reason", MAX_REASON);
  let holdMs = DEFAULT_HOLD_MS;
  if (params?.holdMs !== undefined && params?.holdMs !== null) {
    if (typeof params.holdMs !== "number" || !Number.isFinite(params.holdMs) || params.holdMs < 0) {
      throw surfaceFail("requestReveal", "holdMs must be a non-negative finite number");
    }
    holdMs = Math.min(MAX_HOLD_MS, Math.round(params.holdMs));
  }
  return { reason, holdMs };
}

export function parseClearKinds(params) {
  if (params !== undefined && params !== null && !isSurfaceObject(params)) {
    throw surfaceFail("clear", "params must be an object");
  }
  if (params?.kinds === undefined || params?.kinds === null) return SURFACE_KINDS;
  if (!Array.isArray(params.kinds)) throw surfaceFail("clear", "kinds must be an array");
  for (const kind of params.kinds) {
    if (typeof kind !== "string" || !SURFACE_KINDS.includes(kind)) {
      throw surfaceFail("clear", `unknown kind ${JSON.stringify(kind)}; expected ${SURFACE_KINDS.join(", ")}`);
    }
  }
  return params.kinds.length > 0 ? params.kinds : SURFACE_KINDS;
}
