import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ATTENTION_DISMISS_DEMOTE_THRESHOLD,
  ATTENTION_MAX_PER_WINDOW,
  ATTENTION_WINDOW_MS,
  SURFACE_GLOW_LANE_RANGE,
  SURFACE_LINE_LANE_RANGE,
  clampGlowPriority,
  clampLinePriority,
  compareSurfaceCandidates,
  consumeAttentionQuota,
  createAttentionState,
  effectiveLane,
  laneRank,
  pickWinningCandidate,
  recordAttentionDismiss,
  refundAttentionQuota,
  resolveLineLane,
  restoreAttentionState,
} from "../src/app/islandSurfaceArbitration.mjs";

test("four-lane ranking orders privacy > elevated > active > background and clamps priorities per lane", () => {
  assert.ok(laneRank("privacy") > laneRank("elevated"));
  assert.ok(laneRank("elevated") > laneRank("active"));
  assert.ok(laneRank("active") > laneRank("background"));

  assert.equal(SURFACE_LINE_LANE_RANGE.background.min, 1);
  assert.equal(SURFACE_LINE_LANE_RANGE.background.max, 29);
  assert.equal(SURFACE_LINE_LANE_RANGE.active.min, 30);
  assert.equal(SURFACE_LINE_LANE_RANGE.active.max, 48);
  assert.equal(SURFACE_LINE_LANE_RANGE.elevated.min, 50);
  assert.equal(SURFACE_LINE_LANE_RANGE.elevated.max, 79);

  assert.equal(SURFACE_GLOW_LANE_RANGE.active.min, 35);
  assert.equal(SURFACE_GLOW_LANE_RANGE.active.max, 42);
  assert.equal(SURFACE_GLOW_LANE_RANGE.elevated.min, 50);
  assert.equal(SURFACE_GLOW_LANE_RANGE.elevated.max, 79);
  assert.equal(SURFACE_GLOW_LANE_RANGE.privacy.min, 80);
  assert.equal(SURFACE_GLOW_LANE_RANGE.privacy.max, 90);

  assert.equal(resolveLineLane("ambient"), "background");
  assert.equal(resolveLineLane("active"), "active");
  assert.equal(resolveLineLane("urgent"), "active");
  assert.equal(resolveLineLane("elevated"), "elevated");
  assert.equal(resolveLineLane("active", "elevated"), "elevated");
  assert.equal(resolveLineLane("active", "privacy"), "privacy");

  assert.equal(clampLinePriority("background", 99), 29);
  assert.equal(clampLinePriority("background", -5), 1);
  assert.equal(clampLinePriority("active", 99), 48);
  assert.equal(clampLinePriority("active", 10), 30);
  assert.equal(clampLinePriority("elevated", 99), 79);
  assert.equal(clampLinePriority("elevated", 10), 50);

  assert.equal(clampGlowPriority("background", 40, false), null);
  assert.equal(clampGlowPriority("active", 99, true), 42);
  assert.equal(clampGlowPriority("elevated", 99, true), 79);
  assert.equal(clampGlowPriority("elevated", undefined, false), 58);
  assert.equal(clampGlowPriority("elevated", undefined, true), 68);
});

test("effectiveLane enforces elevated authorization and background demotion", () => {
  assert.equal(effectiveLane("elevated", { elevatedAllowed: true, demoted: false }), "elevated");
  assert.equal(effectiveLane("elevated", { elevatedAllowed: false, demoted: false }), "active");
  assert.equal(effectiveLane("elevated", { elevatedAllowed: true, demoted: true }), "background");
  assert.equal(effectiveLane("active", { elevatedAllowed: false, demoted: true }), "background");
  assert.equal(effectiveLane("background", { elevatedAllowed: true, demoted: false }), "background");
});

test("arbitration prefers higher lane first and newer candidate within the same lane", () => {
  const olderUrgent = { id: "a", lane: "active", priority: 48, updatedAt: 1_000 };
  const newerActive = { id: "b", lane: "active", priority: 32, updatedAt: 2_000 };
  const olderElevated = { id: "c", lane: "elevated", priority: 55, updatedAt: 500 };
  const newerBackground = { id: "d", lane: "background", priority: 29, updatedAt: 9_000 };

  assert.ok(compareSurfaceCandidates(newerActive, olderUrgent) > 0);
  assert.ok(compareSurfaceCandidates(olderElevated, newerActive) > 0);
  assert.ok(compareSurfaceCandidates(olderUrgent, newerBackground) > 0);

  assert.equal(pickWinningCandidate([olderUrgent, newerActive])?.id, "b");
  assert.equal(pickWinningCandidate([olderUrgent, newerActive, olderElevated, newerBackground])?.id, "c");
  assert.equal(pickWinningCandidate([newerBackground, olderUrgent])?.id, "a");

  const tieLow = { id: "x", lane: "active", priority: 32, updatedAt: 5_000 };
  const tieHigh = { id: "y", lane: "active", priority: 48, updatedAt: 5_000 };
  assert.equal(pickWinningCandidate([tieLow, tieHigh])?.id, "y");
});

test("attention quota allows 3 interrupts per 10 minutes, refunds on button click, demotes after 3 consecutive dismissals, and restores cleanly", () => {
  assert.equal(ATTENTION_WINDOW_MS, 600_000);
  assert.equal(ATTENTION_MAX_PER_WINDOW, 3);
  assert.equal(ATTENTION_DISMISS_DEMOTE_THRESHOLD, 3);

  let state = createAttentionState();
  let t = 1_000_000;

  let res = consumeAttentionQuota(state, t);
  assert.equal(res.allowed, true);
  assert.equal(res.remaining, 2);
  state = res.state;

  res = consumeAttentionQuota(state, t + 60_000);
  assert.equal(res.allowed, true);
  assert.equal(res.remaining, 1);
  state = res.state;

  res = consumeAttentionQuota(state, t + 120_000);
  assert.equal(res.allowed, true);
  assert.equal(res.remaining, 0);
  state = res.state;

  res = consumeAttentionQuota(state, t + 180_000);
  assert.equal(res.allowed, false);
  assert.equal(res.reason, "quota-exceeded");
  assert.equal(res.retryAfterMs, 420_000);
  state = res.state;

  const refund = refundAttentionQuota(state, t + 190_000);
  assert.equal(refund.refunded, true);
  state = refund.state;

  res = consumeAttentionQuota(state, t + 200_000);
  assert.equal(res.allowed, true);
  state = res.state;

  res = consumeAttentionQuota(state, t + 600_001);
  assert.equal(res.allowed, true);
  state = res.state;

  let dismiss = recordAttentionDismiss(state, t + 610_000);
  assert.equal(dismiss.demotedNow, false);
  state = dismiss.state;

  dismiss = recordAttentionDismiss(state, t + 620_000);
  assert.equal(dismiss.demotedNow, false);
  state = dismiss.state;

  state = refundAttentionQuota(state, t + 625_000).state;
  assert.equal(state.consecutiveDismissals, 0);

  for (let i = 1; i <= 3; i += 1) {
    dismiss = recordAttentionDismiss(state, t + 630_000 + i * 1_000);
    state = dismiss.state;
    assert.equal(dismiss.demotedNow, i === 3);
  }
  assert.deepEqual(state.demoted, {
    reason: "consecutive-dismissals",
    at: t + 633_000,
    count: 3,
  });

  const blocked = consumeAttentionQuota(state, t + 900_000);
  assert.equal(blocked.allowed, false);
  assert.equal(blocked.reason, "demoted");

  const restored = restoreAttentionState(state);
  assert.equal(restored.demoted, null);
  assert.equal(restored.consecutiveDismissals, 0);
  const afterRestore = consumeAttentionQuota(restored, t + 901_000);
  assert.equal(afterRestore.allowed, true);
});
