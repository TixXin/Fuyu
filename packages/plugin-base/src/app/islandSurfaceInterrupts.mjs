import { recordAttentionDismiss } from "./islandSurfaceArbitration.mjs";
import { clearEntryTimer, surfacePluginCaller } from "./islandSurfaceCommon.mjs";
import {
  parseBannerInput,
  parsePageRequestInput,
  parseStatusInput,
  parseWingsInput,
  pickWinningStatus,
} from "./islandSurfaceInterruptValidate.mjs";

export function showSurfaceBanner(surface, params, caller) {
  const plugin = surfacePluginCaller("showBanner", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "showBanner");
  const parsed = parseBannerInput(params, { declared: surface.declaredOf(plugin), at });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.surfaceAllowed(plugin)) return { accepted: false, reason: "disabled" };
  const quota = surface.consumeAttention(plugin, at);
  if (!quota.allowed) {
    return {
      accepted: false,
      reason: quota.reason,
      ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}),
    };
  }
  surface.attentionOf(plugin).lastBannerAt = at;
  entry.banner = parsed.state;
  surface.scheduleExpiry(entry, "banner", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  return {
    accepted: true,
    id: parsed.state.id,
    grow: parsed.state.grow,
    expiresAt: parsed.state.expiresAt,
    remainingQuota: quota.remaining,
  };
}

export function flashSurfaceWings(surface, params, caller) {
  const plugin = surfacePluginCaller("flashWings", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "flashWings");
  const parsed = parseWingsInput(params, { at });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.surfaceAllowed(plugin)) return { accepted: false, reason: "disabled" };
  entry.wings = parsed.state;
  surface.scheduleExpiry(entry, "wings", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  return {
    accepted: true,
    ttlMs: parsed.ttlMs,
    expiresAt: parsed.state.expiresAt,
  };
}

export function requestSurfacePage(surface, params, caller) {
  const plugin = surfacePluginCaller("requestPage", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "requestPage");
  const parsed = parsePageRequestInput(params, {
    declared: surface.declaredOf(plugin),
    ownedPages: surface.ownedPagesOf(plugin),
    plugin,
    at,
  });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (parsed.state.urgent) {
    if (!surface.urgentPageAllowed(plugin)) return { accepted: false, reason: "disabled" };
    const quota = surface.consumeAttention(plugin, at);
    if (!quota.allowed) {
      return {
        accepted: false,
        reason: quota.reason,
        ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}),
      };
    }
    surface.attentionOf(plugin).lastPageRequestAt = at;
    entry.pageRequest = parsed.state;
    surface.scheduleExpiry(entry, "pageRequest", parsed.ttlMs);
    surface.scheduleEmit(entry, true);
    return {
      accepted: true,
      page: parsed.state.page,
      urgent: true,
      expiresAt: parsed.state.expiresAt,
      remainingQuota: quota.remaining,
    };
  }
  if (!surface.surfaceAllowed(plugin)) return { accepted: false, reason: "disabled" };
  surface.attentionOf(plugin).lastPageRequestAt = at;
  entry.pageRequest = parsed.state;
  surface.scheduleExpiry(entry, "pageRequest", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  return {
    accepted: true,
    page: parsed.state.page,
    urgent: false,
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceStatus(surface, params, caller) {
  const plugin = surfacePluginCaller("setStatus", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setStatus");
  const parsed = parseStatusInput(params, { declared: surface.declaredOf(plugin), at });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.statusAllowed(plugin)) return { accepted: false, reason: "disabled" };
  entry.status = parsed.state;
  surface.scheduleExpiry(entry, "status", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  const winner = pickWinningStatus(surface.entries, at);
  return {
    accepted: true,
    state: parsed.state.state,
    label: parsed.state.label,
    priority: parsed.state.priority,
    expiresAt: parsed.state.expiresAt,
    active: winner?.plugin === plugin,
    winner: winner?.plugin ?? null,
  };
}

export function recordBannerDismiss(entry, current, at, options) {
  let cleared = false;
  if (entry?.banner) {
    clearEntryTimer(entry, "banner");
    entry.banner = null;
    cleared = true;
  }
  const lastBannerAt = current.lastBannerAt;
  const fresh = typeof lastBannerAt === "number" && lastBannerAt > (current.lastDismissedBannerAt ?? -Infinity);
  if (!fresh) return { state: current, demotedNow: false, cleared };
  const { demotedNow, state } = recordAttentionDismiss(current, at, options);
  return { state: { ...state, lastDismissedBannerAt: lastBannerAt }, demotedNow, cleared };
}

export function recordPageRequestDismiss(entry, current, at, options) {
  let cleared = false;
  const wasUrgent = entry?.pageRequest?.urgent === true;
  if (entry?.pageRequest) {
    clearEntryTimer(entry, "pageRequest");
    entry.pageRequest = null;
    cleared = true;
  }
  if (!wasUrgent) return { state: current, demotedNow: false, cleared };
  const lastAt = current.lastPageRequestAt;
  const fresh = typeof lastAt === "number" && lastAt > (current.lastDismissedPageRequestAt ?? -Infinity);
  if (!fresh) return { state: current, demotedNow: false, cleared };
  const { demotedNow, state } = recordAttentionDismiss(current, at, options);
  return { state: { ...state, lastDismissedPageRequestAt: lastAt }, demotedNow, cleared };
}

export function clearBannerOnAction(entry) {
  if (!entry?.banner) return false;
  clearEntryTimer(entry, "banner");
  entry.banner = null;
  return true;
}
