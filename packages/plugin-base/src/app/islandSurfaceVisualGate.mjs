import { clearEntryTimer } from "./islandSurfaceCommon.mjs";
import { flushStatusClear } from "./islandSurfaceInterrupts.mjs";
export const ISLAND_SURFACE_VISUAL_GAP_MS = 5_000;
export const SURFACE_GATED_KINDS = Object.freeze(["trail", "sideRow", "badge"]);

export function isLiveState(state, at) {
  return Boolean(state && (state.expiresAt === null || state.expiresAt === undefined || state.expiresAt > at));
}

const SIGNATURES = {
  trail: (s) => [s.icon, s.label, s.command, s.tone ?? null],
  sideRow: (s) => [s.icon, s.text, s.label ?? null, s.command ?? null, s.tone ?? null],
  badge: (s) => [s.page, s.text ?? null, s.label ?? null, s.tone ?? null],
};

function signatureOf(kind, state) {
  return state ? JSON.stringify(SIGNATURES[kind](state)) : null;
}

function slotOf(entry, kind) {
  if (!entry.visual) entry.visual = {};
  return (entry.visual[kind] ??= { lastAt: -Infinity, pending: null, timer: null });
}

function cancelPending(slot) {
  slot.pending = null;
  if (slot.timer !== null) {
    clearTimeout(slot.timer);
    slot.timer = null;
  }
}

export function clearVisualTimers(entry) {
  for (const slot of Object.values(entry.visual ?? {})) cancelPending(slot);
}

function frozen(surface, plugin) {
  return Boolean(surface.policy.dnd || surface.demotionOf(plugin));
}

function arm(surface, entry, kind, slot, at) {
  if (slot.timer !== null) {
    clearTimeout(slot.timer);
    slot.timer = null;
  }
  if (frozen(surface, entry.plugin)) return;
  const timer = setTimeout(() => {
    slot.timer = null;
    flushEntryVisual(surface, entry);
  }, Math.max(1, slot.lastAt + surface.visualGapMs - at));
  timer.unref?.();
  slot.timer = timer;
}

export function gateVisualChange(surface, entry, kind, nextState, commit, at) {
  const slot = slotOf(entry, kind);
  const live = isLiveState(entry[kind], at) ? entry[kind] : null;
  if (signatureOf(kind, live) === signatureOf(kind, nextState)) {
    cancelPending(slot);
    commit(0);
    return { deferred: false };
  }
  const wait = slot.lastAt + surface.visualGapMs - at;
  if (!frozen(surface, entry.plugin) && wait <= 0) {
    cancelPending(slot);
    slot.lastAt = at;
    commit(0);
    return { deferred: false };
  }
  slot.pending = { commit, at };
  arm(surface, entry, kind, slot, at);
  return { deferred: true, retryAfterMs: frozen(surface, entry.plugin) ? null : Math.max(0, wait) };
}

export function gateVisualClear(surface, entry, kind) {
  if (!SURFACE_GATED_KINDS.includes(kind)) return null;
  const at = surface.now();
  if (isLiveState(entry[kind], at)) {
    const gate = gateVisualChange(surface, entry, kind, null, () => {
      entry[kind] = null;
      clearEntryTimer(entry, kind);
    }, at);
    return gate.deferred ? "deferred" : "applied";
  }
  if (entry.visual?.[kind]) cancelPending(entry.visual[kind]);
  return null;
}

export function flushEntryVisual(surface, entry) {
  if (!entry.visual || frozen(surface, entry.plugin)) return false;
  const at = surface.now();
  let applied = flushStatusClear(surface, entry);
  for (const kind of SURFACE_GATED_KINDS) {
    const slot = entry.visual[kind];
    if (!slot?.pending) continue;
    if (at < slot.lastAt + surface.visualGapMs) {
      if (slot.timer === null) arm(surface, entry, kind, slot, at);
      continue;
    }
    const { commit, at: queuedAt } = slot.pending;
    cancelPending(slot);
    slot.lastAt = at;
    commit(at - queuedAt);
    applied = true;
  }
  return applied;
}

export function flushAllVisual(surface) {
  let applied = false;
  for (const entry of surface.entries.values()) applied = flushEntryVisual(surface, entry) || applied;
  return applied;
}
