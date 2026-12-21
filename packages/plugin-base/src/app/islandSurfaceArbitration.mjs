export const SURFACE_LANES = Object.freeze(["background", "active", "elevated", "privacy"]);

export const SURFACE_LANE_RANK = Object.freeze({
  background: 0,
  active: 1,
  elevated: 2,
  privacy: 3,
});

export const SURFACE_LINE_LANE_RANGE = Object.freeze({
  background: Object.freeze({ min: 1, max: 29, default: 25 }),
  active: Object.freeze({ min: 30, max: 48, default: 32 }),
  elevated: Object.freeze({ min: 50, max: 79, default: 60 }),
});

export const SURFACE_GLOW_LANE_RANGE = Object.freeze({
  active: Object.freeze({ min: 35, max: 42, steady: 35, pulse: 42 }),
  elevated: Object.freeze({ min: 50, max: 79, steady: 58, pulse: 68 }),
  privacy: Object.freeze({ min: 80, max: 90 }),
});

export const ATTENTION_WINDOW_MS = 600_000;
export const ATTENTION_MAX_PER_WINDOW = 3;
export const ATTENTION_DISMISS_DEMOTE_THRESHOLD = 3;

export function laneRank(lane) {
  return Object.hasOwn(SURFACE_LANE_RANK, lane) ? SURFACE_LANE_RANK[lane] : 0;
}

export function resolveLineLane(level, explicitLane) {
  if (typeof explicitLane === "string" && explicitLane) return explicitLane;
  if (level === "ambient") return "background";
  if (level === "elevated") return "elevated";
  return "active";
}

export function clampLinePriority(lane, priority) {
  const range = SURFACE_LINE_LANE_RANGE[lane] ?? SURFACE_LINE_LANE_RANGE.background;
  if (typeof priority !== "number" || !Number.isFinite(priority)) return range.default;
  return Math.min(range.max, Math.max(range.min, Math.round(priority)));
}

export function clampGlowPriority(lane, priority, pulse = false) {
  if (lane === "background") return null;
  const range = SURFACE_GLOW_LANE_RANGE[lane];
  if (!range || lane === "privacy") return null;
  const fallback = pulse ? range.pulse : range.steady;
  if (typeof priority !== "number" || !Number.isFinite(priority)) return fallback;
  return Math.min(range.max, Math.max(range.min, Math.round(priority)));
}

export function effectiveLane(requestedLane, { elevatedAllowed = false, demoted = false } = {}) {
  if (demoted) return "background";
  if (requestedLane === "elevated") return elevatedAllowed ? "elevated" : "active";
  if (requestedLane === "active" || requestedLane === "background") return requestedLane;
  return "background";
}

export function compareSurfaceCandidates(a, b) {
  const laneDelta = laneRank(a.lane) - laneRank(b.lane);
  if (laneDelta !== 0) return laneDelta;
  const timeDelta = (a.updatedAt ?? 0) - (b.updatedAt ?? 0);
  if (timeDelta !== 0) return timeDelta;
  return (a.priority ?? 0) - (b.priority ?? 0);
}

export function pickWinningCandidate(candidates) {
  let best = null;
  for (const item of candidates) {
    if (!item) continue;
    if (!best || compareSurfaceCandidates(item, best) > 0) best = item;
  }
  return best;
}

export function compareAmbientIncumbency(next, current) {
  const laneDelta = laneRank(next.lane ?? "active") - laneRank(current.lane ?? "active");
  if (laneDelta !== 0) return laneDelta;
  const nextClaim = next.claimedAt ?? next.updatedAt ?? 0;
  const currentClaim = current.claimedAt ?? current.updatedAt ?? 0;
  if (nextClaim !== currentClaim) return currentClaim - nextClaim;
  if (next.plugin !== current.plugin) return next.plugin < current.plugin ? 1 : -1;
  return 0;
}

export function createAttentionState(demoted = null) {
  return {
    timestamps: [],
    consecutiveDismissals: 0,
    demoted: demoted ? { ...demoted } : null,
    restoredAt: 0,
    lastRevealAt: -Infinity,
    lastHoldEndedAt: -Infinity,
    lastTintChangeAt: -Infinity,
    lastToneChangeAt: -Infinity,
    toneHistory: {},
    lastInteractAt: -Infinity,
  };
}

export function pruneAttentionWindow(timestamps, now, windowMs = ATTENTION_WINDOW_MS) {
  if (!Array.isArray(timestamps) || timestamps.length === 0) return [];
  const cutoff = now - windowMs;
  return timestamps.filter((ts) => typeof ts === "number" && Number.isFinite(ts) && ts > cutoff);
}

export function consumeAttentionQuota(
  state,
  now,
  { windowMs = ATTENTION_WINDOW_MS, max = ATTENTION_MAX_PER_WINDOW } = {},
) {
  if (state.demoted) {
    return { allowed: false, reason: "demoted", state };
  }
  const live = pruneAttentionWindow(state.timestamps, now, windowMs);
  if (live.length >= max) {
    const retryAfterMs = Math.max(1, live[0] + windowMs - now);
    return {
      allowed: false,
      reason: "quota-exceeded",
      retryAfterMs,
      state: { ...state, timestamps: live },
    };
  }
  const nextTimestamps = [...live, now];
  return {
    allowed: true,
    remaining: Math.max(0, max - nextTimestamps.length),
    state: { ...state, timestamps: nextTimestamps },
  };
}

export function refundAttentionQuota(state, now, { windowMs = ATTENTION_WINDOW_MS } = {}) {
  const live = pruneAttentionWindow(state.timestamps, now, windowMs);
  const refunded = live.length > 0;
  const nextTimestamps = refunded ? live.slice(0, -1) : live;
  return {
    refunded,
    state: {
      ...state,
      timestamps: nextTimestamps,
      consecutiveDismissals: 0,
    },
  };
}

export function recordAttentionDismiss(
  state,
  now,
  { threshold = ATTENTION_DISMISS_DEMOTE_THRESHOLD, windowMs = ATTENTION_WINDOW_MS } = {},
) {
  const live = pruneAttentionWindow(state.timestamps, now, windowMs);
  if (state.demoted) {
    return {
      demotedNow: false,
      state: {
        ...state,
        timestamps: live,
      },
    };
  }
  const count = (state.consecutiveDismissals ?? 0) + 1;
  if (count >= threshold) {
    const demoted = {
      reason: "consecutive-dismissals",
      at: Math.max(now, (state.restoredAt ?? 0) + 1),
      count,
    };
    return {
      demotedNow: true,
      state: {
        ...state,
        timestamps: live,
        consecutiveDismissals: count,
        demoted,
      },
    };
  }
  return {
    demotedNow: false,
    state: {
      ...state,
      timestamps: live,
      consecutiveDismissals: count,
    },
  };
}

export function restoreAttentionState(state, now = 0) {
  const restoredAt = Math.max(now, state.restoredAt ?? 0, state.demoted?.at ?? 0);
  return {
    ...state,
    timestamps: [],
    consecutiveDismissals: 0,
    demoted: null,
    restoredAt,
  };
}
