import assert from "node:assert/strict";
import { test } from "node:test";
import { mapSurfaceSnapshot } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import {
  REVEAL_DISMISS_WINDOW_MS,
  createPluginRevealDismissTracker,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceDismiss.ts";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withPluginSurfacePref,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";

const PLUGIN = "@alice/pinger";

function revealSnapshot(at, requestedAt) {
  return {
    at,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: PLUGIN,
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: { holdMs: 4_000, holdUntil: requestedAt + 4_000, requestedAt, expiresAt: requestedAt + 4_000 },
        hold: null,
        demotion: null,
      },
    ],
  };
}

test("N1: three manual tucks within one plugin reveal count once and the island is not pulled out again", () => {
  const tracker = createPluginRevealDismissTracker();
  const prefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, PLUGIN, { reveal: true });
  const requestedAt = 10_000;
  const reports = [];
  let pulledOut = 0;
  let lastActive = null;
  let now = requestedAt;

  for (let click = 0; click < 3; click += 1) {
    const mapped = mapSurfaceSnapshot(revealSnapshot(now, requestedAt), prefs, {
      now,
      dismissedReveals: tracker.dismissedRevealKeys(),
    });
    if (mapped.activeReveal) {
      lastActive = mapped.activeReveal;
      pulledOut += 1;
      tracker.recordRevealActivated(PLUGIN, now);
    } else {
      assert.equal(tracker.isRevealSuppressed(PLUGIN), true);
    }
    now += 1_000;
    const dismissed = tracker.consumeManualTuck(lastActive, now);
    if (dismissed) reports.push(dismissed);
  }

  assert.deepEqual(reports, [PLUGIN]);
  assert.equal(pulledOut, 1);
  const after = mapSurfaceSnapshot(revealSnapshot(now, requestedAt), prefs, {
    now,
    dismissedReveals: tracker.dismissedRevealKeys(),
  });
  assert.equal(after.activeReveal, null);
  assert.equal(after.contributions.some((item) => item.kind === "reveal" || item.kind === "hold"), false);

  tracker.releaseSuppression();
  assert.equal(tracker.isRevealSuppressed(PLUGIN), false);

  const next = mapSurfaceSnapshot(revealSnapshot(now + 40_000, now + 39_000), prefs, {
    now: now + 40_000,
    dismissedReveals: tracker.dismissedRevealKeys(),
  });
  assert.equal(next.activeReveal?.plugin, PLUGIN);
});

test("N4: a manual tuck still counts after the reveal's own expiry, within the dismiss window", () => {
  const tracker = createPluginRevealDismissTracker();
  const active = { plugin: PLUGIN, mode: "allowed", requestedAt: 1_000, expiresAt: 5_000 };
  tracker.recordRevealActivated(PLUGIN, 1_500);
  assert.equal(tracker.consumeManualTuck(active, 5_000 + 10_000), PLUGIN);

  tracker.releaseSuppression();
  const later = { plugin: PLUGIN, mode: "allowed", requestedAt: 100_000, expiresAt: 104_000 };
  tracker.recordRevealActivated(PLUGIN, 100_500);
  assert.equal(tracker.consumeManualTuck(later, 100_500 + REVEAL_DISMISS_WINDOW_MS + 1), null);
});
