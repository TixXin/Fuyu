import { serviceError } from "../host/services.mjs";
import {
  clampGlowPriority,
  clampLinePriority,
  effectiveLane,
  resolveLineLane,
} from "./islandSurfaceArbitration.mjs";
import {
  SURFACE_GLOW_TONES,
  SURFACE_KINDS,
  SURFACE_SERVICE_NAME,
  checkSurfaceRestricted,
  checkSurfaceWindowOnly,
  isSurfaceObject,
  surfaceFail,
  surfacePluginCaller,
} from "./islandSurfaceCommon.mjs";
import {
  DEFAULT_URGENT_HOVER_CARD_TTL_MS,
  SURFACE_ACTION_ICONS,
  SURFACE_BUILTIN_HOVER_CATEGORIES,
  SURFACE_HOVER_CATEGORIES,
  SURFACE_SEGMENT_KINDS,
  checkCommand,
  optionalText,
  parseCoverUrl,
  parseHoverCardInput,
  parseSegments,
  parseTtl,
  requireSurfacePermission,
  requiredText,
  summarizeSegments,
} from "./islandSurfaceMedia.mjs";

export {
  DEFAULT_URGENT_HOVER_CARD_TTL_MS,
  SURFACE_ACTION_ICONS,
  SURFACE_BUILTIN_HOVER_CATEGORIES,
  SURFACE_GLOW_TONES,
  SURFACE_HOVER_CATEGORIES,
  SURFACE_KINDS,
  SURFACE_SEGMENT_KINDS,
  SURFACE_SERVICE_NAME,
  checkSurfaceRestricted,
  checkSurfaceWindowOnly,
  isSurfaceObject,
  parseCoverUrl,
  parseHoverCardInput,
  requireSurfacePermission,
  surfaceFail,
  surfacePluginCaller,
};

export const SURFACE_LEVELS = Object.freeze(["ambient", "active", "urgent", "elevated"]);
export const SURFACE_PLUGIN_LANES = Object.freeze(["background", "active", "elevated"]);
export const SURFACE_GLOW_LANES = Object.freeze(["active", "elevated"]);
export const SURFACE_LINE_PRIORITY = Object.freeze({ ambient: 25, active: 32, urgent: 48, elevated: 60 });
export const SURFACE_GLOW_PRIORITY = Object.freeze({ steady: 35, pulse: 42, elevatedSteady: 58, elevatedPulse: 68 });
export const SURFACE_ELEVATED_PERMISSION = "island:surface-elevated";
export const SURFACE_FORCE_REVEAL_PERMISSION = "island:surface-force-reveal";

export const DEFAULT_LINE_TTL_MS = 60_000;
export const DEFAULT_ELEVATED_LINE_TTL_MS = 30_000;
export const DEFAULT_GLOW_TTL_MS = 15_000;
export const DEFAULT_PROGRESS_TTL_MS = 120_000;
export const DEFAULT_HOLD_TTL_MS = 60_000;
export const MAX_HOLD_CONTINUOUS_MS = 300_000;

const ICON_TOKEN = /^[a-z0-9-]{1,32}$/i;
const MAX_TEXT = 64;
const MAX_PROGRESS_LABEL = 40;
const MAX_REASON = 64;
const MAX_HOLD_MS = 10_000;
const DEFAULT_HOLD_MS = 4_000;
const MIN_LINE_TTL_MS = 1_000;
const MAX_LINE_TTL_MS = 3_600_000;
const MAX_ELEVATED_LINE_TTL_MS = 300_000;
const MIN_GLOW_TTL_MS = 500;
const MAX_GLOW_TTL_MS = 300_000;
const MIN_HOLD_TTL_MS = 1_000;
const MAX_HOLD_TTL_MS = 300_000;

export function parseLineInput(params, { declared = null, elevatedAllowed = false, demoted = false, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setLine", "params must be an object");
  const segments = parseSegments(params.segments, "setLine");
  const rawText = optionalText(params.text, "setLine", "text", MAX_TEXT);
  if (!rawText && !segments) throw surfaceFail("setLine", "text must not be empty");
  const text = rawText ?? summarizeSegments(segments, at);
  const icon = optionalText(params.icon, "setLine", "icon", 32);
  if (icon !== undefined && !ICON_TOKEN.test(icon)) throw surfaceFail("setLine", "icon must be 1-32 letters, digits or '-'");
  const command = checkCommand(params.command, "setLine", "command", declared);
  const level = params.level === undefined ? "active" : params.level;
  if (typeof level !== "string" || !SURFACE_LEVELS.includes(level)) {
    throw surfaceFail("setLine", `level must be one of ${SURFACE_LEVELS.join(", ")}`);
  }
  if (params.lane !== undefined && typeof params.lane !== "string") {
    throw surfaceFail("setLine", `lane must be one of ${SURFACE_PLUGIN_LANES.join(", ")}`);
  }
  const requestedLane = resolveLineLane(level, params.lane);
  if (requestedLane === "privacy") {
    throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} setLine: the "privacy" lane is reserved for Fuyu system indicators`);
  }
  if (!SURFACE_PLUGIN_LANES.includes(requestedLane)) {
    throw surfaceFail("setLine", `lane must be one of ${SURFACE_PLUGIN_LANES.join(", ")}`);
  }
  if (params.drop !== undefined && typeof params.drop !== "boolean") throw surfaceFail("setLine", "drop must be a boolean");
  if (params.always !== undefined && typeof params.always !== "boolean") throw surfaceFail("setLine", "always must be a boolean");
  if (params.priority !== undefined && (typeof params.priority !== "number" || !Number.isFinite(params.priority))) {
    throw surfaceFail("setLine", "priority must be a finite number");
  }
  const wantsElevated = requestedLane === "elevated" || params.drop === true || params.always === true;
  if (wantsElevated) requireSurfacePermission(declared, SURFACE_ELEVATED_PERMISSION, "setLine");
  const lane = effectiveLane(requestedLane, { elevatedAllowed, demoted });
  const defaultPriority = requestedLane === "elevated" ? SURFACE_LINE_PRIORITY.elevated : SURFACE_LINE_PRIORITY[level];
  const rawPriority = params.priority !== undefined ? params.priority : defaultPriority;
  const priority = clampLinePriority(lane, rawPriority);
  const drop = lane === "elevated" && params.drop === true;
  const always = lane === "elevated" && params.always === true;
  const ttlFallback = lane === "background" ? null : lane === "elevated" ? DEFAULT_ELEVATED_LINE_TTL_MS : DEFAULT_LINE_TTL_MS;
  const ttlMax = lane === "elevated" ? MAX_ELEVATED_LINE_TTL_MS : MAX_LINE_TTL_MS;
  const ttlMs = parseTtl(params.ttlMs, "setLine", MIN_LINE_TTL_MS, ttlMax, ttlFallback);
  const expiresAt = ttlMs === null ? null : at + ttlMs;
  return {
    ttlMs,
    demoted: demoted && requestedLane !== "background",
    state: {
      text,
      ...(icon ? { icon } : {}),
      ...(segments ? { segments } : {}),
      ...(command ? { command } : {}),
      level,
      lane,
      priority,
      ...(drop ? { drop: true } : {}),
      ...(always ? { always: true } : {}),
      updatedAt: at,
      expiresAt,
    },
  };
}

export function parseGlowInput(params, { declared = null, elevatedAllowed = false, demoted = false, at } = {}) {
  if (!isSurfaceObject(params)) throw surfaceFail("setGlow", "params must be an object");
  if (typeof params.tone !== "string" || !SURFACE_GLOW_TONES.includes(params.tone)) {
    throw surfaceFail("setGlow", `tone must be one of ${SURFACE_GLOW_TONES.join(", ")}`);
  }
  if (params.pulse !== undefined && typeof params.pulse !== "boolean") {
    throw surfaceFail("setGlow", "pulse must be a boolean");
  }
  if (params.lane !== undefined && typeof params.lane !== "string") {
    throw surfaceFail("setGlow", `lane must be one of ${SURFACE_GLOW_LANES.join(", ")}`);
  }
  if (params.priority !== undefined && (typeof params.priority !== "number" || !Number.isFinite(params.priority))) {
    throw surfaceFail("setGlow", "priority must be a finite number");
  }
  const requestedLane = params.lane ?? "active";
  if (requestedLane === "privacy") {
    throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} setGlow: the "privacy" lane is reserved for Fuyu system indicators`);
  }
  if (!SURFACE_GLOW_LANES.includes(requestedLane)) {
    throw surfaceFail("setGlow", `lane must be one of ${SURFACE_GLOW_LANES.join(", ")}`);
  }
  if (requestedLane === "elevated") requireSurfacePermission(declared, SURFACE_ELEVATED_PERMISSION, "setGlow");
  if (demoted) return { demoted: true, ttlMs: null, state: null };
  const lane = requestedLane === "elevated" && elevatedAllowed ? "elevated" : "active";
  const pulse = params.pulse === true;
  const ttlMs = parseTtl(params.ttlMs, "setGlow", MIN_GLOW_TTL_MS, MAX_GLOW_TTL_MS, DEFAULT_GLOW_TTL_MS);
  const priority = clampGlowPriority(lane, params.priority, pulse);
  return { demoted: false, ttlMs, state: { tone: params.tone, pulse, lane, priority, updatedAt: at, expiresAt: at + ttlMs } };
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
    const remaining = Math.max(MIN_LINE_TTL_MS, Math.min(MAX_LINE_TTL_MS, Math.round(params.startedAt + params.durationMs - at)));
    const ttlMs = parseTtl(params.ttlMs, "setProgress", MIN_LINE_TTL_MS, MAX_LINE_TTL_MS, remaining);
    return {
      ttlMs,
      state: { startedAt: params.startedAt, durationMs: params.durationMs, ...(label ? { label } : {}), updatedAt: at, expiresAt: at + ttlMs },
    };
  }
  if (typeof params.value !== "number" || !Number.isFinite(params.value) || params.value < 0 || params.value > 1) {
    throw surfaceFail("setProgress", "value must be a finite number between 0 and 1");
  }
  const ttlMs = parseTtl(params.ttlMs, "setProgress", MIN_LINE_TTL_MS, MAX_LINE_TTL_MS, DEFAULT_PROGRESS_TTL_MS);
  return { ttlMs, state: { value: params.value, ...(label ? { label } : {}), updatedAt: at, expiresAt: at + ttlMs } };
}

export function parseHoldInput(params, at) {
  if (params !== undefined && params !== null && !isSurfaceObject(params)) {
    throw surfaceFail("setHold", "params must be an object");
  }
  const reason = optionalText(params?.reason, "setHold", "reason", MAX_REASON);
  const ttlMs = parseTtl(params?.ttlMs, "setHold", MIN_HOLD_TTL_MS, MAX_HOLD_TTL_MS, DEFAULT_HOLD_TTL_MS);
  return { ttlMs, state: { ...(reason ? { reason } : {}), updatedAt: at, expiresAt: at + ttlMs } };
}

export function parseRevealInput(params, { declared = null } = {}) {
  if (params !== undefined && params !== null && !isSurfaceObject(params)) {
    throw surfaceFail("requestReveal", "params must be an object");
  }
  const reason = optionalText(params?.reason, "requestReveal", "reason", MAX_REASON);
  if (params?.force !== undefined && typeof params.force !== "boolean") {
    throw surfaceFail("requestReveal", "force must be a boolean");
  }
  const force = params?.force === true;
  if (force) requireSurfacePermission(declared, SURFACE_FORCE_REVEAL_PERMISSION, "requestReveal");
  let holdMs = DEFAULT_HOLD_MS;
  if (params?.holdMs !== undefined && params?.holdMs !== null) {
    if (typeof params.holdMs !== "number" || !Number.isFinite(params.holdMs) || params.holdMs < 0) {
      throw surfaceFail("requestReveal", "holdMs must be a non-negative finite number");
    }
    holdMs = Math.min(MAX_HOLD_MS, Math.round(params.holdMs));
  }
  return { reason, holdMs, force };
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

export function parseFeedbackInput(params) {
  if (!isSurfaceObject(params)) throw surfaceFail("reportFeedback", "params must be an object");
  const plugin = requiredText(params.plugin, "reportFeedback", "plugin", 120);
  if (params.kind !== "action" && params.kind !== "interact" && params.kind !== "dismiss") {
    throw surfaceFail("reportFeedback", 'kind must be "action", "interact" or "dismiss"');
  }
  const target = params.target === undefined || params.target === null ? "reveal" : params.target;
  if (target !== "reveal" && target !== "banner" && target !== "pageRequest") {
    throw surfaceFail("reportFeedback", 'target must be "reveal", "banner", or "pageRequest"');
  }
  return { plugin, kind: params.kind, target };
}

export function parseRestoreInput(params) {
  if (!isSurfaceObject(params)) throw surfaceFail("restorePlugin", "params must be an object");
  return { plugin: requiredText(params.plugin, "restorePlugin", "plugin", 120) };
}
