import { PEER_WINDOW } from "../protocol.mjs";
import { serviceError } from "../host/services.mjs";
import { ATTENTION_DISMISS_DEMOTE_THRESHOLD, clampLinePriority, restoreAttentionState } from "./islandSurfaceArbitration.mjs";

export const SURFACE_SERVICE_NAME = "island.surface/v1";
export const SURFACE_GLOW_TONES = Object.freeze(["accent", "success", "warning", "danger", "info"]);
export const SURFACE_KINDS = Object.freeze(["line", "glow", "progress", "hoverCard", "reveal", "hold"]);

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

export function checkSurfaceWindowOnly(method, caller) {
  checkSurfaceRestricted(method, caller);
  if (typeof caller?.plugin === "string" && caller.plugin !== "") {
    throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} ${method}: only Fuyu's own windows may call ${method}`);
  }
}

export function createSurfaceEntry(plugin) {
  return {
    plugin,
    line: null,
    glow: null,
    progress: null,
    hoverCard: null,
    reveal: null,
    hold: null,
    lastRevealAt: -Infinity,
    writes: [],
    timers: { line: null, glow: null, progress: null, hoverCard: null, reveal: null, hold: null },
    emitTimer: null,
    lastEmitAt: -Infinity,
  };
}

export function clearEntryTimer(entry, kind) {
  if (entry.timers[kind] !== null && entry.timers[kind] !== undefined) {
    clearTimeout(entry.timers[kind]);
    entry.timers[kind] = null;
  }
}

export function clearAllEntryTimers(entry) {
  for (const kind of SURFACE_KINDS) clearEntryTimer(entry, kind);
  if (entry.emitTimer !== null && entry.emitTimer !== undefined) {
    clearTimeout(entry.emitTimer);
    entry.emitTimer = null;
  }
}

export function enforceDemotionOnEntry(entry) {
  if (!entry) return;
  for (const kind of ["reveal", "glow", "hold"]) {
    clearEntryTimer(entry, kind);
    entry[kind] = null;
  }
  if (entry.line) {
    const { drop: _drop, always: _always, ...rest } = entry.line;
    entry.line = { ...rest, lane: "background", priority: clampLinePriority("background", entry.line.priority) };
  }
}

export function normalizeDemotion(value) {
  if (!isSurfaceObject(value) || value.reason !== "consecutive-dismissals") return null;
  const at = typeof value.at === "number" && Number.isFinite(value.at) ? Math.round(value.at) : 0;
  const count =
    typeof value.count === "number" && Number.isFinite(value.count) && value.count > 0
      ? Math.round(value.count)
      : ATTENTION_DISMISS_DEMOTE_THRESHOLD;
  return { reason: "consecutive-dismissals", at, count };
}

export function normalizePolicyInput(params, current) {
  if (!isSurfaceObject(params)) throw surfaceFail("setPolicy", "params must be an object");
  const allowReveal = typeof params.allowReveal === "boolean" ? params.allowReveal : current.allowReveal;
  const defaultReveal = typeof params.defaultReveal === "boolean" ? params.defaultReveal : current.defaultReveal;
  const dnd = typeof params.dnd === "boolean" ? params.dnd : current.dnd;
  const plugins = isSurfaceObject(params.plugins) ? {} : { ...current.plugins };
  if (isSurfaceObject(params.plugins)) {
    for (const [id, pref] of Object.entries(params.plugins)) {
      if (!isSurfaceObject(pref)) continue;
      plugins[id] = {
        ...(typeof pref.surface === "boolean" ? { surface: pref.surface } : {}),
        ...(typeof pref.glow === "boolean" ? { glow: pref.glow } : {}),
        ...(typeof pref.reveal === "boolean" ? { reveal: pref.reveal } : {}),
        ...(typeof pref.hold === "boolean" ? { hold: pref.hold } : {}),
        ...(typeof pref.elevated === "boolean" ? { elevated: pref.elevated } : {}),
        ...(typeof pref.forceReveal === "boolean" ? { forceReveal: pref.forceReveal } : {}),
      };
    }
  }
  return { allowReveal, defaultReveal, dnd, plugins };
}

export function syncPolicyDemotions(rawDemotions, attention, attentionOf, entries) {
  if (!isSurfaceObject(rawDemotions)) return;
  const incoming = new Set();
  for (const [id, raw] of Object.entries(rawDemotions)) {
    const demotion = normalizeDemotion(raw);
    if (!demotion) continue;
    incoming.add(id);
    const current = attentionOf(id);
    if (!current.demoted) {
      attention.set(id, { ...current, demoted: demotion });
      enforceDemotionOnEntry(entries.get(id));
    }
  }
  for (const [id, state] of attention) {
    if (state.demoted && !incoming.has(id)) attention.set(id, restoreAttentionState(state));
  }
}

export function clonePluginState(plugin, entry, demotion) {
  return {
    plugin,
    line: entry.line
      ? {
          ...entry.line,
          ...(Array.isArray(entry.line.segments) ? { segments: entry.line.segments.map((seg) => ({ ...seg })) } : {}),
        }
      : null,
    glow: entry.glow ? { ...entry.glow } : null,
    progress: entry.progress ? { ...entry.progress } : null,
    hoverCard: entry.hoverCard
      ? {
          ...entry.hoverCard,
          ...(entry.hoverCard.action ? { action: { ...entry.hoverCard.action } } : {}),
          ...(entry.hoverCard.secondaryAction ? { secondaryAction: { ...entry.hoverCard.secondaryAction } } : {}),
        }
      : null,
    reveal: entry.reveal ? { ...entry.reveal } : null,
    hold: entry.hold ? { ...entry.hold } : null,
    demotion: demotion ? { ...demotion } : null,
  };
}

export function hasAnyContent(entry) {
  return Boolean(entry.line || entry.glow || entry.progress || entry.hoverCard || entry.reveal || entry.hold);
}

export function checkEntryRateLimit(entry, method, at, rateWindowMs, rateMax) {
  const cutoff = at - rateWindowMs;
  while (entry.writes.length > 0 && entry.writes[0] <= cutoff) entry.writes.shift();
  if (entry.writes.length >= rateMax) {
    throw serviceError("rate-limited", `${SURFACE_SERVICE_NAME} ${method}: at most ${rateMax} updates per ${rateWindowMs} ms`, {
      service: SURFACE_SERVICE_NAME,
      retryAfterMs: Math.max(1, entry.writes[0] + rateWindowMs - at),
    });
  }
  entry.writes.push(at);
  return at;
}

export function pruneEntries(entries, at) {
  for (const entry of entries.values()) {
    for (const kind of SURFACE_KINDS) {
      if (entry[kind]?.expiresAt !== null && entry[kind]?.expiresAt !== undefined && entry[kind].expiresAt <= at) {
        clearEntryTimer(entry, kind);
        entry[kind] = null;
      }
    }
  }
}

export function buildSurfaceSnapshot(entries, attention, dnd, at) {
  pruneEntries(entries, at);
  const plugins = [];
  for (const [plugin, entry] of entries) {
    if (hasAnyContent(entry)) plugins.push(clonePluginState(plugin, entry, attention.get(plugin)?.demoted ?? null));
  }
  const demotions = {};
  for (const [plugin, state] of attention) if (state.demoted) demotions[plugin] = { ...state.demoted };
  return { plugins, demotions, dnd, at };
}
