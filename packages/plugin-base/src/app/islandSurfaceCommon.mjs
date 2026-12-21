import { clearVisualTimers } from "./islandSurfaceVisualGate.mjs";
import { PEER_WINDOW } from "../protocol.mjs";
import { defineService } from "../services.mjs";
import { ownerOf } from "../host/owner.mjs";
import { SOURCE } from "../host/sources.mjs";
import { serviceError } from "../host/services.mjs";
import { ATTENTION_DISMISS_DEMOTE_THRESHOLD, clampLinePriority, recordAttentionDismiss } from "./islandSurfaceArbitration.mjs";
import { cloneInterruptFields } from "./islandSurfaceInterrupts.mjs";
import { normalizeOwnedPagesPolicy } from "./islandSurfacePageOwnership.mjs";

export const SURFACE_SERVICE_NAME = "island.surface/v1";
export const SURFACE_GLOW_TONES = Object.freeze(["accent", "success", "warning", "danger", "info"]);
export const SURFACE_KINDS = Object.freeze(["line", "glow", "progress", "hoverCard", "reveal", "hold", "banner", "wings", "pageRequest", "status", "trail", "sideRow", "badge", "tint"]);

export const ISLAND_SURFACE_DEF = defineService(SURFACE_SERVICE_NAME, {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    setHold: true,
    requestReveal: true,
    setTrail: true,
    setSideRow: true,
    setBadge: true,
    setTint: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
    reportFeedback: true,
    restorePlugin: true,
    showBanner: true,
    flashWings: true,
    requestPage: true,
    setStatus: true,
  },
  events: { changed: true },
});

export function findLoaderEntry(ctx, plugin) {
  const entries = ctx?.loader?.entries?.();
  if (!entries) return null;
  for (const entry of entries) if (entry.options?.id === plugin) return entry;
  return null;
}

export function resolveDeclaredMetadata(ctx, plugin, override) {
  if (typeof override === "function") return override(plugin);
  const entry = findLoaderEntry(ctx, plugin);
  const declared = entry?.options?.[SOURCE]?.declared ?? null;
  if (declared) return declared;
  const permissions = Array.isArray(entry?.options?.permissions) ? entry.options.permissions : null;
  return permissions ? { permissions } : null;
}

export function bindSurfaceLifecycle(ctx, surface) {
  const offStatus = ctx.on("internal/status", (fiber) => {
    if (fiber?.state !== 0) return;
    const id = ownerOf(fiber) ?? (typeof fiber?.runtime?.name === "string" ? fiber.runtime.name : null);
    if (id && surface.entries.has(id)) surface.release(id);
  });
  const offPartial = ctx.on("loader/partial-dispose", () => surface.reapStopped());
  const offRemote = ctx.on("plugin-base/remote-plugin-gone", (plugin) => surface.release(plugin));
  const offDispose = ctx.effect(() => () => surface.releaseAll(), "island.surface");
  return () => {
    offStatus();
    offPartial();
    offRemote();
    void offDispose();
  };
}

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

export function resolveSnapshotScope(caller, isPlugin) {
  const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (plugin === null) return null;
  const fromWindow = typeof caller?.window === "string" && caller.window !== "";
  if (!fromWindow && plugin === "root" && !isPlugin(plugin)) return null;
  return plugin;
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
    banner: null,
    wings: null,
    pageRequest: null,
    status: null,
    trail: null,
    sideRow: null,
    badge: null,
    tint: null,
    writes: [],
    timers: { line: null, glow: null, progress: null, hoverCard: null, reveal: null, hold: null, banner: null, wings: null, pageRequest: null, status: null, trail: null, sideRow: null, badge: null, tint: null },
    visual: {},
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
  clearVisualTimers(entry);
  if (entry.statusClearTimer) clearTimeout(entry.statusClearTimer);
  entry.statusClearTimer = null;
  entry.statusClearPending = false;
  if (entry.emitTimer !== null && entry.emitTimer !== undefined) {
    clearTimeout(entry.emitTimer);
    entry.emitTimer = null;
  }
}

export function enforceDemotionOnEntry(entry) {
  if (!entry) return false;
  let changed = false;
  for (const kind of ["reveal", "glow", "hold", "banner", "wings", "pageRequest", "status", "tint"]) {
    clearEntryTimer(entry, kind);
    if (entry[kind] !== null) {
      entry[kind] = null;
      changed = true;
    }
  }
  if (entry.line) {
    const nextPriority = clampLinePriority("background", entry.line.priority);
    if (entry.line.lane !== "background" || entry.line.priority !== nextPriority || entry.line.drop || entry.line.always) {
      const { drop: _drop, always: _always, ...rest } = entry.line;
      entry.line = { ...rest, lane: "background", priority: nextPriority };
      changed = true;
    }
  }
  return changed;
}

export function noteHoldEnded(att, hold, endedAt) {
  att.lastHoldEndedAt = Math.max(att.lastHoldEndedAt ?? -Infinity, endedAt);
  const startedAt = hold?.sessionStartedAt ?? hold?.updatedAt ?? endedAt;
  att.holdRunMs = (att.holdRunMs ?? 0) + Math.max(0, endedAt - startedAt);
  att.holdRunEndedAt = Math.max(att.holdRunEndedAt ?? -Infinity, endedAt);
}

export function recordHoldEnded(entry, att, at) {
  if (!entry?.hold || !att) return;
  noteHoldEnded(att, entry.hold, Math.min(at, entry.hold.expiresAt ?? at));
}

export function recordRevealDismiss(entry, current, at, options) {
  let revealCleared = false;
  if (entry?.reveal) {
    clearEntryTimer(entry, "reveal");
    entry.reveal = null;
    revealCleared = true;
  }
  const lastRevealAt = current.lastRevealAt;
  const fresh = typeof lastRevealAt === "number" && lastRevealAt > (current.lastDismissedRevealAt ?? -Infinity);
  if (!fresh) return { state: current, demotedNow: false, revealCleared };
  const { demotedNow, state } = recordAttentionDismiss(current, at, options);
  return { state: { ...state, lastDismissedRevealAt: lastRevealAt }, demotedNow, revealCleared };
}

export function applyHoldRequest(entry, att, at, parsed, { holdCooldownMs, idleTuckMs, lastIdleTuckAt, maxHoldContinuousMs, consumeQuota }) {
  if (entry.hold && entry.hold.expiresAt > at) {
    const sessionStartedAt = entry.hold.sessionStartedAt ?? entry.hold.updatedAt;
    const capAt = entry.hold.capAt ?? sessionStartedAt + maxHoldContinuousMs;
    if (entry.hold.expiresAt >= capAt || at >= capAt) {
      return {
        accepted: false,
        reason: "rate-limited",
        retryAfterMs: Math.max(1, capAt + idleTuckMs - at),
      };
    }
    const expiresAt = Math.min(at + parsed.ttlMs, capAt);
    const ttlMs = Math.max(1, expiresAt - at);
    return {
      accepted: true,
      ttlMs,
      expiresAt,
      capExpiresAt: capAt,
      state: { ...parsed.state, sessionStartedAt, capAt, expiresAt },
    };
  }
  if (entry.hold && entry.hold.expiresAt <= at) {
    noteHoldEnded(att, entry.hold, entry.hold.expiresAt);
    clearEntryTimer(entry, "hold");
    entry.hold = null;
  }
  const elapsed = at - (att.lastHoldEndedAt ?? -Infinity);
  if (elapsed < holdCooldownMs) {
    return { accepted: false, reason: "rate-limited", retryAfterMs: holdCooldownMs - elapsed };
  }
  const runEndedAt = att.holdRunEndedAt ?? -Infinity;
  if ((lastIdleTuckAt ?? -Infinity) >= runEndedAt || at - runEndedAt >= idleTuckMs) {
    att.holdRunMs = 0;
  }
  const runRemaining = maxHoldContinuousMs - (att.holdRunMs ?? 0);
  if (runRemaining <= 0) {
    return { accepted: false, reason: "rate-limited", retryAfterMs: Math.max(1, idleTuckMs - (at - runEndedAt)) };
  }
  const quota = consumeQuota();
  if (!quota.allowed) {
    return {
      accepted: false,
      reason: quota.reason,
      ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}),
    };
  }
  const capAt = at + runRemaining;
  const expiresAt = Math.min(at + parsed.ttlMs, capAt);
  const ttlMs = Math.max(1, expiresAt - at);
  return {
    accepted: true,
    ttlMs,
    expiresAt,
    capExpiresAt: capAt,
    remainingQuota: quota.remaining,
    state: { ...parsed.state, sessionStartedAt: at, capAt, expiresAt },
  };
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

export function normalizePolicyInput(params, current, at) {
  if (!isSurfaceObject(params)) throw surfaceFail("setPolicy", "params must be an object");
  const allowReveal = typeof params.allowReveal === "boolean" ? params.allowReveal : current.allowReveal;
  const defaultReveal = typeof params.defaultReveal === "boolean" ? params.defaultReveal : current.defaultReveal;
  const allowTint = typeof params.allowTint === "boolean" ? params.allowTint : (current.allowTint ?? true);
  const dnd = typeof params.dnd === "boolean" ? params.dnd : current.dnd;
  const lastIdleTuckAt = params.idleTucked === true ? at : current.lastIdleTuckAt;
  const idleTuckMs =
    typeof params.idleTuckMs === "number" && Number.isFinite(params.idleTuckMs) && params.idleTuckMs > 0
      ? Math.round(params.idleTuckMs)
      : current.idleTuckMs;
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
        ...(typeof pref.urgentPage === "boolean" ? { urgentPage: pref.urgentPage } : {}),
        ...(typeof pref.status === "boolean" ? { status: pref.status } : {}),
      };
    }
  }
  return { allowReveal, defaultReveal, allowTint, dnd, plugins, ownedPages: normalizeOwnedPagesPolicy(params, current), lastIdleTuckAt, idleTuckMs };
}

export function syncPolicyDemotions(rawDemotions, attention, attentionOf, entries) {
  if (!isSurfaceObject(rawDemotions)) return false;
  let changed = false;
  for (const [id, raw] of Object.entries(rawDemotions)) {
    const demotion = normalizeDemotion(raw);
    if (!demotion) continue;
    const current = attentionOf(id);
    if (!current.demoted && demotion.at > (current.restoredAt ?? 0)) {
      attention.set(id, { ...current, demoted: demotion });
      enforceDemotionOnEntry(entries.get(id));
      changed = true;
    }
  }
  return changed;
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
    ...cloneInterruptFields(entry),
    trail: entry.trail ? { ...entry.trail } : null,
    sideRow: entry.sideRow ? { ...entry.sideRow } : null,
    badge: entry.badge ? { ...entry.badge } : null,
    tint: entry.tint ? { ...entry.tint } : null,
    demotion: demotion ? { ...demotion } : null,
  };
}

export function hasAnyContent(entry) {
  return SURFACE_KINDS.some((kind) => Boolean(entry[kind]));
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

export function pruneEntries(entries, at, attention) {
  for (const entry of entries.values()) {
    for (const kind of SURFACE_KINDS) {
      if (entry[kind]?.expiresAt !== null && entry[kind]?.expiresAt !== undefined && entry[kind].expiresAt <= at) {
        if (kind === "hold" && attention) {
          const att = attention.get(entry.plugin);
          if (att) noteHoldEnded(att, entry[kind], entry[kind].expiresAt);
        }
        clearEntryTimer(entry, kind);
        entry[kind] = null;
      }
    }
  }
}

export function buildSurfaceSnapshot(entries, attention, dnd, at, scopedPlugin = null) {
  pruneEntries(entries, at, attention);
  const plugins = [];
  if (scopedPlugin) {
    const entry = entries.get(scopedPlugin);
    const demotion = attention.get(scopedPlugin)?.demoted ?? null;
    if (entry && hasAnyContent(entry)) plugins.push(clonePluginState(scopedPlugin, entry, demotion));
    const demotions = demotion ? { [scopedPlugin]: { ...demotion } } : {};
    return { plugins, demotions, dnd: false, at };
  }
  for (const [plugin, entry] of entries) {
    if (hasAnyContent(entry)) plugins.push(clonePluginState(plugin, entry, attention.get(plugin)?.demoted ?? null));
  }
  const demotions = {};
  for (const [plugin, state] of attention) if (state.demoted) demotions[plugin] = { ...state.demoted };
  return { plugins, demotions, dnd, at };
}
