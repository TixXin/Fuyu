import { refundAttentionQuota, restoreAttentionState } from "./islandSurfaceArbitration.mjs";
import {
  applyHoldRequest,
  checkSurfaceWindowOnly,
  enforceDemotionOnEntry,
  recordRevealDismiss,
  surfacePluginCaller,
} from "./islandSurfaceCommon.mjs";
import {
  clearBannerOnAction,
  recordBannerDismiss,
  recordPageRequestDismiss,
} from "./islandSurfaceInterrupts.mjs";
import { parseFeedbackInput, parseHoldInput, parseRestoreInput, parseRevealInput } from "./islandSurfaceValidate.mjs";

const MIN_REVEAL_MS = 1_500;

export function setSurfaceHold(surface, params, caller) {
  const plugin = surfacePluginCaller("setHold", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setHold");
  const parsed = parseHoldInput(params, at);
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.holdAllowed(plugin)) return { accepted: false, reason: "disabled" };
  const result = applyHoldRequest(entry, surface.attentionOf(plugin), at, parsed, {
    holdCooldownMs: surface.holdCooldownMs,
    idleTuckMs: surface.policy.idleTuckMs,
    lastIdleTuckAt: surface.policy.lastIdleTuckAt,
    maxHoldContinuousMs: surface.maxHoldContinuousMs,
    consumeQuota: () => surface.consumeAttention(plugin, at),
  });
  if (!result.accepted) return result;
  entry.hold = result.state;
  surface.scheduleExpiry(entry, "hold", result.ttlMs);
  surface.scheduleEmit(entry);
  return {
    accepted: true,
    expiresAt: result.expiresAt,
    capExpiresAt: result.capExpiresAt,
    ...(result.remainingQuota !== undefined ? { remainingQuota: result.remainingQuota } : {}),
  };
}

export function requestSurfaceReveal(surface, params, caller) {
  const plugin = surfacePluginCaller("requestReveal", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "requestReveal");
  const { reason, holdMs, force } = parseRevealInput(params, { declared: surface.declaredOf(plugin) });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.revealAllowed(plugin, force)) return { accepted: false, reason: "disabled" };
  const att = surface.attentionOf(plugin);
  const elapsed = at - (att.lastRevealAt ?? -Infinity);
  if (elapsed < surface.revealCooldownMs) return { accepted: false, reason: "rate-limited", retryAfterMs: surface.revealCooldownMs - elapsed };
  const quota = surface.consumeAttention(plugin, at);
  if (!quota.allowed) return { accepted: false, reason: quota.reason, ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}) };
  const duration = Math.max(holdMs, MIN_REVEAL_MS);
  const expiresAt = at + duration;
  surface.attentionOf(plugin).lastRevealAt = at;
  entry.reveal = { ...(reason ? { reason } : {}), ...(force ? { force: true } : {}), holdMs, holdUntil: holdMs > 0 ? at + holdMs : 0, requestedAt: at, expiresAt };
  surface.scheduleExpiry(entry, "reveal", duration);
  surface.scheduleEmit(entry);
  return { accepted: true, holdMs, expiresAt, remainingQuota: quota.remaining };
}

export function reportSurfaceFeedback(surface, params, caller) {
  checkSurfaceWindowOnly("reportFeedback", caller);
  const { plugin, kind, target } = parseFeedbackInput(params);
  const at = surface.now();
  const current = surface.attentionOf(plugin);
  const entry = surface.entries.get(plugin);
  if (kind === "interact") {
    current.lastInteractAt = at;
    return { ok: true, demoted: Boolean(current.demoted), demotion: current.demoted ? { ...current.demoted } : null };
  }
  if (kind === "action") {
    const { state } = refundAttentionQuota(current, at, { windowMs: surface.attentionWindowMs });
    surface.attention.set(plugin, state);
    if (clearBannerOnAction(entry)) surface.emitNow(entry ?? null);
    return { ok: true, demoted: Boolean(state.demoted), demotion: state.demoted ? { ...state.demoted } : null };
  }
  const dismissOpts = { threshold: surface.dismissDemoteThreshold, windowMs: surface.attentionWindowMs };
  const result =
    target === "banner"
      ? recordBannerDismiss(entry, current, at, dismissOpts)
      : target === "pageRequest"
        ? recordPageRequestDismiss(entry, current, at, dismissOpts)
        : recordRevealDismiss(entry, current, at, dismissOpts);
  surface.attention.set(plugin, result.state);
  if (result.demotedNow) enforceDemotionOnEntry(entry);
  if (result.demotedNow || result.revealCleared || result.cleared) surface.emitNow(entry ?? null);
  return { ok: true, demoted: Boolean(result.state.demoted), demotion: result.state.demoted ? { ...result.state.demoted } : null };
}

export function restoreSurfacePlugin(surface, params, caller) {
  checkSurfaceWindowOnly("restorePlugin", caller);
  const { plugin } = parseRestoreInput(params);
  const current = surface.attentionOf(plugin);
  const wasDemoted = Boolean(current.demoted);
  surface.attention.set(plugin, restoreAttentionState(current, surface.now()));
  if (wasDemoted) {
    surface.flushVisual(plugin);
    surface.emitNow(surface.entries.get(plugin) ?? null);
  }
  return { ok: true, restored: wasDemoted };
}
