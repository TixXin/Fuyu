import { recordAttentionDismiss } from "./islandSurfaceArbitration.mjs";
import { clearEntryTimer, isSurfaceObject, surfacePluginCaller } from "./islandSurfaceCommon.mjs";
import {
  parseBannerInput,
  parsePageRequestInput,
  parseStatusInput,
  parseWingsInput,
  pickWinningStatus,
} from "./islandSurfaceInterruptValidate.mjs";

function isLiveInterrupt(state, at) {
  return Boolean(state && (state.expiresAt === null || state.expiresAt === undefined || state.expiresAt > at));
}

export function cloneInterruptFields(entry) {
  return {
    banner: entry.banner ? { ...entry.banner, actions: entry.banner.actions.map((a) => ({ ...a })) } : null,
    wings: entry.wings
      ? {
          ...entry.wings,
          ...(entry.wings.left ? { left: { ...entry.wings.left } } : {}),
          ...(entry.wings.right ? { right: { ...entry.wings.right } } : {}),
        }
      : null,
    pageRequest: entry.pageRequest ? { ...entry.pageRequest } : null,
    status: entry.status ? { ...entry.status } : null,
  };
}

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
  const att = surface.attentionOf(plugin);
  const elapsed = at - (att.lastWingsAt ?? -Infinity);
  if (elapsed < surface.wingsCooldownMs) {
    return { accepted: false, reason: "rate-limited", retryAfterMs: surface.wingsCooldownMs - elapsed };
  }
  const quota = surface.consumeAttention(plugin, at);
  if (!quota.allowed) {
    return {
      accepted: false,
      reason: quota.reason,
      ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}),
    };
  }
  surface.attentionOf(plugin).lastWingsAt = at;
  entry.wings = parsed.state;
  surface.scheduleExpiry(entry, "wings", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  return {
    accepted: true,
    ttlMs: parsed.ttlMs,
    expiresAt: parsed.state.expiresAt,
    remainingQuota: quota.remaining,
  };
}

export function requestSurfacePage(surface, params, caller) {
  const plugin = surfacePluginCaller("requestPage", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "requestPage");
  const parsed = parsePageRequestInput(params, {
    declared: surface.declaredOf(plugin),
    ownedPages: surface.ownedPagesOf(plugin),
    allOwnedPages: surface.policy.ownedPages,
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
      ...(parsed.pending ? { pending: true } : {}),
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
    ...(parsed.pending ? { pending: true } : {}),
    expiresAt: parsed.state.expiresAt,
  };
}

export function setSurfaceStatus(surface, params, caller) {
  const plugin = surfacePluginCaller("setStatus", caller);
  const entry = surface.entryOf(plugin);
  const at = surface.checkRateLimit(entry, "setStatus");
  const parsed = parseStatusInput(params, {
    declared: surface.declaredOf(plugin),
    elevatedAllowed: surface.elevatedAllowed(plugin),
    demoted: Boolean(surface.demotionOf(plugin)),
    at,
  });
  if (surface.policy.dnd) return { accepted: false, reason: "dnd" };
  if (surface.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
  if (!surface.statusAllowed(plugin)) return { accepted: false, reason: "disabled" };
  const att = surface.attentionOf(plugin);
  const nextKey = `${parsed.state.state}:${parsed.state.blink ? 1 : 0}`;
  const stateChanged = att.lastStatusKey !== undefined && att.lastStatusKey !== nextKey;
  if (stateChanged) {
    const elapsed = at - (att.lastStatusChangeAt ?? -Infinity);
    if (elapsed < surface.statusChangeCooldownMs) {
      return {
        accepted: false,
        reason: "rate-limited",
        retryAfterMs: surface.statusChangeCooldownMs - elapsed,
      };
    }
  }
  if (att.lastStatusKey === undefined || stateChanged) {
    att.lastStatusKey = nextKey;
    att.lastStatusChangeAt = at;
  }
  cancelStatusClear(entry);
  const prevLive = isLiveInterrupt(entry.status, at);
  const claimedAt =
    prevLive && entry.status.state === parsed.state.state && entry.status.priority === parsed.state.priority
      ? (entry.status.claimedAt ?? entry.status.updatedAt)
      : at;
  entry.status = { ...parsed.state, claimedAt };
  surface.scheduleExpiry(entry, "status", parsed.ttlMs);
  surface.scheduleEmit(entry, true);
  const winner = pickWinningStatus(surface.entries, at);
  return {
    accepted: true,
    state: parsed.state.state,
    label: parsed.state.label,
    priority: parsed.state.priority,
    blink: parsed.state.blink,
    ...(parsed.blinkReason ? { blinkReason: parsed.blinkReason } : {}),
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

function cancelStatusClear(entry) {
  if (entry.statusClearTimer) clearTimeout(entry.statusClearTimer);
  entry.statusClearTimer = null;
  entry.statusClearPending = false;
}

function applyStatusClear(surface, entry, at) {
  const att = surface.attentionOf(entry.plugin);
  cancelStatusClear(entry);
  clearEntryTimer(entry, "status");
  entry.status = null;
  att.lastStatusKey = "none";
  att.lastStatusChangeAt = at;
}

export function flushStatusClear(surface, entry) {
  if (!entry.statusClearPending) return false;
  const at = surface.now();
  const att = surface.attentionOf(entry.plugin);
  if (at - (att.lastStatusChangeAt ?? -Infinity) < surface.statusChangeCooldownMs) return false;
  const live = isLiveInterrupt(entry.status, at);
  if (live) applyStatusClear(surface, entry, at);
  else cancelStatusClear(entry);
  return live;
}

export function gateStatusClear(surface, entry) {
  const at = surface.now();
  if (!isLiveInterrupt(entry.status, at)) {
    cancelStatusClear(entry);
    return null;
  }
  const att = surface.attentionOf(entry.plugin);
  const frozen = surface.policy.dnd || surface.demotionOf(entry.plugin);
  const wait = (att.lastStatusChangeAt ?? -Infinity) + surface.statusChangeCooldownMs - at;
  if (frozen || att.lastStatusKey === undefined || att.lastStatusKey === "none" || wait <= 0) {
    applyStatusClear(surface, entry, at);
    return "applied";
  }
  entry.statusClearPending = true;
  if (entry.statusClearTimer) clearTimeout(entry.statusClearTimer);
  entry.statusClearTimer = setTimeout(() => {
    entry.statusClearTimer = null;
    if (flushStatusClear(surface, entry)) surface.emitNow(entry);
  }, Math.max(1, wait));
  entry.statusClearTimer.unref?.();
  return "deferred";
}
