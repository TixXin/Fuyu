import { compareAmbientIncumbency } from "./islandSurfaceArbitration.mjs";
import { clearEntryTimer, surfacePluginCaller } from "./islandSurfaceCommon.mjs";
import { gateVisualChange, isLiveState } from "./islandSurfaceVisualGate.mjs";
import {
  DEFAULT_TINT_STRENGTH,
  MAX_BADGE_LABEL,
  MAX_BADGE_TEXT,
  MAX_SIDE_ROW_LABEL,
  MAX_SIDE_ROW_TEXT,
  MAX_TRAIL_LABEL,
  SURFACE_BUILTIN_PAGE_IDS,
  SURFACE_SIDE_ROW_HEIGHT,
  normalizeHexTint,
  ownedByOtherPlugin,
  parseBadgeInput,
  parseSideRowInput,
  parseTintInput,
  parseTrailInput,
} from "./islandSurfaceAmbientParse.mjs";

export {
  DEFAULT_TINT_STRENGTH,
  MAX_BADGE_LABEL,
  MAX_BADGE_TEXT,
  MAX_SIDE_ROW_LABEL,
  MAX_SIDE_ROW_TEXT,
  MAX_TRAIL_LABEL,
  SURFACE_BUILTIN_PAGE_IDS,
  SURFACE_SIDE_ROW_HEIGHT,
  normalizeHexTint,
  parseBadgeInput,
  parseSideRowInput,
  parseTintInput,
  parseTrailInput,
};

export const ISLAND_SURFACE_TINT_COOLDOWN_MS = 30_000;

function checkToneChangeCooldown(surface, plugin, kind, nextTone, hasLivePrev, at) {
  const att = surface.attentionOf(plugin);
  const history = att.toneHistory ?? (att.toneHistory = {});
  const prev = history[kind] ?? null;
  const normalized = nextTone ?? null;
  if (!prev) return { allowed: true, changed: false, att, history, normalized };
  const toneDiffers = hasLivePrev ? prev.tone !== normalized : normalized !== null;
  if (!toneDiffers) return { allowed: true, changed: false, att, history, normalized };
  const lastAt = Math.max(prev.at, att.lastToneChangeAt ?? -Infinity, att.lastTintChangeAt ?? -Infinity);
  const elapsed = at - lastAt;
  if (elapsed < surface.tintCooldownMs) {
    return { allowed: false, retryAfterMs: surface.tintCooldownMs - elapsed };
  }
  return { allowed: true, changed: true, att, history, normalized };
}

function shifted(state, shift) {
  return shift && state.expiresAt !== null && state.expiresAt !== undefined ? { ...state, expiresAt: state.expiresAt + shift } : state;
}

function recordToneHistory(check, kind, at) {
  check.history[kind] = { tone: check.normalized, at };
  if (check.changed) check.att.lastToneChangeAt = at;
}

function findAmbientIncumbent(surface, kind, plugin, candidate, at) {
  let best = null;
  for (const [otherPlugin, otherEntry] of surface.entries) {
    if (otherPlugin === plugin) continue;
    const item = otherEntry[kind];
    if (!isLiveState(item, at)) continue;
    if (kind === "tint" && (surface.demotionOf(otherPlugin) || !surface.tintAllowed(otherPlugin))) continue;
    const otherCandidate = {
      plugin: otherPlugin,
      lane: item.lane ?? "active",
      claimedAt: item.claimedAt ?? item.updatedAt,
      updatedAt: item.updatedAt,
    };
    if (compareAmbientIncumbency(otherCandidate, candidate) > 0) {
      if (!best || compareAmbientIncumbency(otherCandidate, best) > 0) best = otherCandidate;
    }
  }
  return best;
}

export function reconcilePendingBadges(entries, allOwnedPages) {
  if (!allOwnedPages || typeof allOwnedPages !== "object") return false;
  let changed = false;
  for (const [plugin, entry] of entries) {
    if (!entry.badge) continue;
    const target = entry.badge.page;
    if (ownedByOtherPlugin(allOwnedPages, plugin, target)) {
      clearEntryTimer(entry, "badge");
      entry.badge = null;
      changed = true;
      continue;
    }
    if (!Object.hasOwn(allOwnedPages, plugin)) continue;
    const owned = allOwnedPages[plugin];
    if (Array.isArray(owned) && owned.includes(target)) {
      if (entry.badge.pending) {
        const { pending: _pending, ...verified } = entry.badge;
        entry.badge = verified;
        changed = true;
      }
    } else {
      clearEntryTimer(entry, "badge");
      entry.badge = null;
      changed = true;
    }
  }
  return changed;
}

export function setSurfaceTrail(surface, params, caller) {
  const plugin = surfacePluginCaller("setTrail", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setTrail");
  const parsed = parseTrailInput(params, {
    declared: surface.declaredOf(plugin),
    elevatedAllowed: surface.elevatedAllowed(plugin),
    demoted: Boolean(surface.demotionOf(plugin)),
    at,
  });
  const hasLivePrev = isLiveState(entry.trail, at);
  const toneCheck = checkToneChangeCooldown(surface, plugin, "trail", parsed.state.tone, hasLivePrev, at);
  if (!toneCheck.allowed) return { accepted: false, reason: "rate-limited", retryAfterMs: toneCheck.retryAfterMs };
  const claimedAt = hasLivePrev ? (entry.trail.claimedAt ?? entry.trail.updatedAt) : at;
  const nextState = { ...parsed.state, claimedAt };
  const incumbent = findAmbientIncumbent(surface, "trail", plugin, { plugin, ...nextState }, at);
  const gate = gateVisualChange(surface, entry, "trail", nextState, (shift) => {
    recordToneHistory(toneCheck, "trail", at + shift);
    entry.trail = shifted(nextState, shift);
    surface.scheduleExpiry(entry, "trail", parsed.ttlMs);
    surface.scheduleEmit(entry);
  }, at);
  return {
    ...(gate.deferred ? { deferred: true, retryAfterMs: gate.retryAfterMs } : {}),
    accepted: true,
    icon: nextState.icon,
    label: nextState.label,
    command: nextState.command,
    lane: nextState.lane,
    ...(nextState.tone ? { tone: nextState.tone } : {}),
    ...(incumbent ? { queued: true, holder: incumbent.plugin } : {}),
    expiresAt: nextState.expiresAt,
  };
}

export function setSurfaceSideRow(surface, params, caller) {
  const plugin = surfacePluginCaller("setSideRow", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setSideRow");
  const parsed = parseSideRowInput(params, { declared: surface.declaredOf(plugin), at });
  const hasLivePrev = isLiveState(entry.sideRow, at);
  const toneCheck = checkToneChangeCooldown(surface, plugin, "sideRow", parsed.state.tone, hasLivePrev, at);
  if (!toneCheck.allowed) return { accepted: false, reason: "rate-limited", retryAfterMs: toneCheck.retryAfterMs };
  const gate = gateVisualChange(surface, entry, "sideRow", parsed.state, (shift) => {
    recordToneHistory(toneCheck, "sideRow", at + shift);
    entry.sideRow = shifted(parsed.state, shift);
    surface.scheduleExpiry(entry, "sideRow", parsed.ttlMs);
    surface.scheduleEmit(entry);
  }, at);
  return {
    ...(gate.deferred ? { deferred: true, retryAfterMs: gate.retryAfterMs } : {}),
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
    allOwnedPages: surface.policy.ownedPages,
    at,
  });
  const hasLivePrev = isLiveState(entry.badge, at);
  const toneCheck = checkToneChangeCooldown(surface, plugin, "badge", parsed.state.tone, hasLivePrev, at);
  if (!toneCheck.allowed) return { accepted: false, reason: "rate-limited", retryAfterMs: toneCheck.retryAfterMs };
  const gate = gateVisualChange(surface, entry, "badge", parsed.state, (shift) => {
    recordToneHistory(toneCheck, "badge", at + shift);
    entry.badge = shifted(parsed.state, shift);
    surface.scheduleExpiry(entry, "badge", parsed.ttlMs);
    surface.scheduleEmit(entry);
  }, at);
  return {
    ...(gate.deferred ? { deferred: true, retryAfterMs: gate.retryAfterMs } : {}),
    accepted: true,
    page: parsed.state.page,
    ...(parsed.state.text ? { text: parsed.state.text } : {}),
    ...(parsed.state.label ? { label: parsed.state.label } : {}),
    ...(parsed.state.tone ? { tone: parsed.state.tone } : {}),
    ...(parsed.pending ? { pending: true } : {}),
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceTint(surface, params, caller) {
  const plugin = surfacePluginCaller("setTint", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setTint");
  const parsed = parseTintInput(params, {
    declared: surface.declaredOf(plugin),
    elevatedAllowed: surface.elevatedAllowed(plugin),
    demoted: Boolean(surface.demotionOf(plugin)),
    at,
  });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) {
    clearEntryTimer(entry, "tint");
    if (entry.tint !== null) {
      entry.tint = null;
      surface.scheduleEmit(entry);
    }
    return { accepted: false, reason: "demoted" };
  }
  if (!surface.tintAllowed(plugin)) {
    clearEntryTimer(entry, "tint");
    if (entry.tint !== null) {
      entry.tint = null;
      surface.scheduleEmit(entry);
    }
    return { accepted: false, reason: "disabled" };
  }
  const att = surface.attentionOf(plugin);
  const hasLivePrev = isLiveState(entry.tint, at);
  const sameVisual =
    hasLivePrev &&
    entry.tint.color === parsed.state.color &&
    entry.tint.strength === parsed.state.strength &&
    (entry.tint.lane ?? "active") === parsed.state.lane;
  if (!sameVisual) {
    const lastAt = Math.max(att.lastTintChangeAt ?? -Infinity, att.lastToneChangeAt ?? -Infinity);
    const elapsed = at - lastAt;
    if (elapsed < surface.tintCooldownMs) {
      return { accepted: false, reason: "rate-limited", retryAfterMs: surface.tintCooldownMs - elapsed };
    }
    att.lastTintChangeAt = at;
  }
  const claimedAt = hasLivePrev ? (entry.tint.claimedAt ?? entry.tint.updatedAt) : at;
  const nextState = { ...parsed.state, claimedAt };
  const incumbent = findAmbientIncumbent(surface, "tint", plugin, { plugin, ...nextState }, at);
  entry.tint = nextState;
  surface.scheduleExpiry(entry, "tint", parsed.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    color: nextState.color,
    strength: nextState.strength,
    lane: nextState.lane,
    ...(incumbent ? { queued: true, holder: incumbent.plugin } : {}),
    expiresAt: nextState.expiresAt,
  };
}
