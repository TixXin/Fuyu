import assert from "node:assert/strict";
import { test } from "node:test";
import { contrastRatio } from "../../../src/desktop/ui/features/media/coverColor.ts";
import { aggregateContributions } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  mapSurfaceSnapshot,
  SURFACE_CARD_ACTION_PREFIX,
  SURFACE_LINE_ACTION,
  SURFACE_SIDE_ROW_ACTION_PREFIX,
  SURFACE_TRAIL_ACTION,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import { computeSafeIslandTint } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceTint.ts";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withPluginSurfaceDemotion,
  withPluginSurfacePref,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";

test("S1 bridge: DND, demotion, glow off, and motion/tint toggle disable plugin tint and strip ambient tones", () => {
  const now = 50_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/theme",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        trail: { icon: "video", label: "Join", command: "join", tone: "danger", claimedAt: now - 100, updatedAt: now, expiresAt: null },
        sideRow: { icon: "calendar", text: "14:00", label: "Meeting", command: "join", tone: "warning", updatedAt: now, expiresAt: null },
        badge: { page: "own-page", text: "2", label: "2 items", tone: "danger", updatedAt: now, expiresAt: null },
        tint: { color: "#ff2200", strength: 0.4, claimedAt: now - 100, updatedAt: now, expiresAt: null },
        demotion: null,
      },
    ],
  };
  const owned = new Map([["@alice/theme", new Set(["own-page"])]]);

  const normal = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now, ownedPagesByPlugin: owned });
  assert.equal(normal.contributions.some((c) => c.kind === "style"), true);
  assert.equal(normal.activeTrail?.tone, "danger");
  assert.equal(normal.sideRows[0]?.tone, "warning");

  const dndMapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now, ownedPagesByPlugin: owned, dnd: true });
  assert.equal(dndMapped.contributions.some((c) => c.kind === "style"), false);
  assert.equal(dndMapped.activeTrail?.tone, undefined);
  assert.equal(dndMapped.sideRows[0]?.tone, undefined);
  assert.equal(dndMapped.contributions.find((c) => c.kind === "badge")?.tone, undefined);

  const demotedPrefs = withPluginSurfaceDemotion(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/theme", {
    reason: "consecutive-dismissals",
    at: now,
    count: 3,
  });
  const demotedMapped = mapSurfaceSnapshot(snapshot, demotedPrefs, { now, ownedPagesByPlugin: owned });
  assert.equal(demotedMapped.contributions.some((c) => c.kind === "style"), false);
  assert.equal(demotedMapped.activeTrail?.tone, undefined);

  const glowOffPrefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/theme", { glow: false });
  const glowOffMapped = mapSurfaceSnapshot(snapshot, glowOffPrefs, { now, ownedPagesByPlugin: owned });
  assert.equal(glowOffMapped.contributions.some((c) => c.kind === "style"), false);
  assert.equal(glowOffMapped.activeTrail?.tone, undefined);

  const motionOffMapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, {
    now,
    ownedPagesByPlugin: owned,
    allowTint: false,
  });
  assert.equal(motionOffMapped.contributions.some((c) => c.kind === "style"), false);
});

test("M1 bridge: only actions of an actively revealing plugin get reveal-refund feedbackKind; trail and sideRow always report interact", () => {
  const now = 60_000;
  const basePlugin = {
    plugin: "@alice/cal",
    line: { text: "Meeting soon", level: "active", lane: "active", priority: 32, command: "open", updatedAt: now, expiresAt: now + 30_000 },
    glow: null,
    progress: null,
    hoverCard: { title: "Standup", subtitle: "Room A", category: "plugin", urgent: false, action: { label: "Open", command: "open" }, updatedAt: now, expiresAt: null },
    reveal: null,
    hold: null,
    trail: { icon: "video", label: "Join", command: "join", updatedAt: now, expiresAt: null },
    sideRow: { icon: "calendar", text: "14:00", command: "join", updatedAt: now, expiresAt: null },
    badge: null,
    tint: null,
    demotion: null,
  };

  const withoutReveal = mapSurfaceSnapshot({ at: now, dnd: false, demotions: {}, plugins: [basePlugin] }, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now });
  assert.equal(withoutReveal.actions[SURFACE_TRAIL_ACTION]?.feedbackKind, "interact");
  assert.equal(withoutReveal.actions[`${SURFACE_SIDE_ROW_ACTION_PREFIX}@alice/cal`]?.feedbackKind, "interact");
  assert.equal(withoutReveal.actions[SURFACE_LINE_ACTION]?.feedbackKind, "interact");
  assert.equal(withoutReveal.actions[`${SURFACE_CARD_ACTION_PREFIX}@alice/cal`]?.feedbackKind, "interact");

  const allowReveal = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/cal", { reveal: true });
  const withReveal = mapSurfaceSnapshot(
    {
      at: now,
      dnd: false,
      demotions: {},
      plugins: [
        {
          ...basePlugin,
          reveal: { reason: "due", holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now, expiresAt: now + 4_000 },
        },
      ],
    },
    allowReveal,
    { now },
  );
  assert.equal(withReveal.actions[SURFACE_LINE_ACTION]?.feedbackKind, "action");
  assert.equal(withReveal.actions[`${SURFACE_CARD_ACTION_PREFIX}@alice/cal`]?.feedbackKind, "action");
  assert.equal(withReveal.actions[SURFACE_TRAIL_ACTION]?.feedbackKind, "interact");
  assert.equal(withReveal.actions[`${SURFACE_SIDE_ROW_ACTION_PREFIX}@alice/cal`]?.feedbackKind, "interact");
});

test("M3 bridge and aggregation: trail/tint honor lane priority + first-claimant incumbency, and built-in tint overrides plugin surface tint", () => {
  const now = 80_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/incumbent",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        trail: { icon: "video", label: "Join A", command: "a", lane: "active", claimedAt: now - 5_000, updatedAt: now - 5_000, expiresAt: now + 20_000 },
        sideRow: null,
        badge: null,
        tint: { color: "#114488", strength: 0.3, lane: "active", claimedAt: now - 5_000, updatedAt: now - 5_000, expiresAt: now + 20_000 },
        demotion: null,
      },
      {
        plugin: "@bob/refresher",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        trail: { icon: "bell", label: "Spam B", command: "b", lane: "active", claimedAt: now - 1_000, updatedAt: now, expiresAt: now + 20_000 },
        sideRow: null,
        badge: null,
        tint: { color: "#881111", strength: 0.4, lane: "active", claimedAt: now - 1_000, updatedAt: now, expiresAt: now + 20_000 },
        demotion: null,
      },
    ],
  };

  const mapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now });
  assert.equal(mapped.activeTrail?.plugin, "@alice/incumbent");
  const pluginTint = mapped.contributions.find((c) => c.kind === "style");
  assert.equal(pluginTint?.kind === "style" ? pluginTint.tint : null, "#114488");

  const withElevatedPrefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@carol/vip", { elevated: true });
  const withElevated = mapSurfaceSnapshot(
    {
      ...snapshot,
      plugins: [
        ...snapshot.plugins,
        {
          plugin: "@carol/vip",
          line: null,
          glow: null,
          progress: null,
          hoverCard: null,
          reveal: null,
          hold: null,
          trail: { icon: "alert", label: "VIP", command: "c", lane: "elevated", claimedAt: now, updatedAt: now, expiresAt: now + 10_000 },
          sideRow: null,
          badge: null,
          tint: { color: "#226633", strength: 0.3, lane: "elevated", claimedAt: now, updatedAt: now, expiresAt: now + 10_000 },
          demotion: null,
        },
      ],
    },
    withElevatedPrefs,
    { now },
  );
  assert.equal(withElevated.activeTrail?.plugin, "@carol/vip");
  const vipTint = withElevated.contributions.find((c) => c.kind === "style");
  assert.equal(vipTint?.kind === "style" ? vipTint.tint : null, "#226633");

  const combined = aggregateContributions(
    [
      [{ kind: "style", tint: "#114488", tintStrength: 0.3, tintSource: "surface" }],
      [{ kind: "style", tint: "#e11d48" }],
    ],
    true,
  );
  assert.equal(combined.style.tint, "#e11d48");
  assert.equal(combined.style.tintSource, undefined);

  const fallback = aggregateContributions(
    [[{ kind: "style", tint: "#114488", tintStrength: 0.3, tintSource: "surface" }]],
    true,
  );
  assert.equal(fallback.style.tint, "#114488");
  assert.equal(fallback.style.tintSource, "surface");
});

test("L1: computeSafeIslandTint also preserves contrast against custom user taskTextColor", () => {
  const customInk = "#8e8e93";
  const baseBg = "#111114";
  const baseline = contrastRatio(customInk, baseBg);
  const result = computeSafeIslandTint({
    color: "#ff0000",
    strength: 1,
    baseBackground: baseBg,
    opacity: 96,
    isLight: false,
    primaryInk: customInk,
  });
  assert.ok(result);
  const actual = contrastRatio(customInk, result.backgroundHex);
  assert.ok(actual >= Math.min(7, baseline - 0.1), `expected >= ${Math.min(7, baseline - 0.1).toFixed(2)}, got ${actual.toFixed(2)}`);
});
