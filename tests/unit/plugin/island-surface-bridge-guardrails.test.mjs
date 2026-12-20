import assert from "node:assert/strict";
import { test } from "node:test";
import {
  aggregateContributions,
  GLOW_PRIORITY,
  LINE_PRIORITY,
} from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  isSafeSurfaceCoverUrl,
  mapSurfaceSnapshot,
  SURFACE_LINE_ITEM,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  normalizePluginSurfacePrefs,
  surfacePolicyOf,
  withPluginSurfaceDemotion,
  withPluginSurfacePref,
  withSyncedSurfaceDemotions,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";

test("four-lane bridge arbitration ranks elevated > active > background, newer wins within same lane, and privacy stays highest", () => {
  const now = 100_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/older-urgent",
        line: { text: "Older urgent", level: "urgent", lane: "active", priority: 48, updatedAt: now - 5_000, expiresAt: now + 30_000 },
        glow: { tone: "danger", pulse: true, lane: "active", priority: 42, updatedAt: now - 5_000, expiresAt: now + 10_000 },
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        demotion: null,
      },
      {
        plugin: "@alice/newer-active",
        line: { text: "Newer active", level: "active", lane: "active", priority: 32, updatedAt: now - 1_000, expiresAt: now + 30_000 },
        glow: { tone: "info", pulse: false, lane: "active", priority: 35, updatedAt: now - 1_000, expiresAt: now + 10_000 },
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        demotion: null,
      },
      {
        plugin: "@alice/bg",
        line: { text: "Background", level: "ambient", lane: "background", priority: 25, updatedAt: now, expiresAt: null },
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        demotion: null,
      },
    ],
  };

  const mappedSameLane = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now });
  assert.equal(mappedSameLane.activeLine?.plugin, "@alice/newer-active");
  assert.equal(mappedSameLane.activeLine?.lane, "active");
  const activeGlow = mappedSameLane.contributions.find((item) => item.kind === "glow");
  assert.equal(activeGlow?.reason, "plugin-surface.@alice/newer-active");

  const withElevated = {
    ...snapshot,
    plugins: [
      ...snapshot.plugins,
      {
        plugin: "@alice/vip",
        line: { text: "Meeting in 2m", level: "elevated", lane: "elevated", priority: 70, drop: true, always: true, updatedAt: now - 10_000, expiresAt: now + 20_000 },
        glow: { tone: "warning", pulse: true, lane: "elevated", priority: 68, updatedAt: now - 10_000, expiresAt: now + 10_000 },
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        demotion: null,
      },
    ],
  };

  const withoutOptIn = mapSurfaceSnapshot(withElevated, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now });
  assert.equal(withoutOptIn.activeLine?.plugin, "@alice/newer-active");
  assert.equal(withoutOptIn.activeLine?.drop, undefined);
  assert.equal(withoutOptIn.activeLine?.always, undefined);

  const optedInPrefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/vip", { elevated: true });
  const withOptIn = mapSurfaceSnapshot(withElevated, optedInPrefs, { now });
  assert.equal(withOptIn.activeLine?.plugin, "@alice/vip");
  assert.equal(withOptIn.activeLine?.lane, "elevated");
  assert.equal(withOptIn.activeLine?.priority, 70);
  assert.equal(withOptIn.activeLine?.drop, true);
  assert.equal(withOptIn.activeLine?.always, true);

  const combinedPrivacy = aggregateContributions(
    [
      withOptIn.contributions,
      [{ kind: "glow", color: "#ff453a", priority: GLOW_PRIORITY.camera, reason: "device-use.camera" }],
      [{ kind: "line", item: "agent.interjection", priority: LINE_PRIORITY.agentInterjection }],
    ],
    true,
  );
  assert.equal(combinedPrivacy.lines[0].item, SURFACE_LINE_ITEM);
  assert.equal(combinedPrivacy.lines[0].drop, true);
  assert.equal(combinedPrivacy.lines[0].always, true);
  assert.equal(combinedPrivacy.glow?.reason, "device-use.camera");
});

test("bridge enforces DND silence, auto-demotion to background, independent hold, force reveal, segments, and safe cover/category", () => {
  const now = 200_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/rich",
        line: {
          text: "Focus 01:30",
          segments: [
            { kind: "icon", icon: "timer", tone: "accent" },
            { kind: "text", text: "Focus" },
            { kind: "countdown", targetAt: now + 90_000 },
          ],
          level: "elevated",
          lane: "elevated",
          priority: 65,
          drop: true,
          always: true,
          updatedAt: now,
          expiresAt: now + 30_000,
        },
        glow: { tone: "success", pulse: true, lane: "elevated", priority: 68, updatedAt: now, expiresAt: now + 10_000 },
        progress: { value: 0.75, updatedAt: now, expiresAt: now + 60_000 },
        hoverCard: {
          title: "Now Playing",
          subtitle: "Artist",
          category: "music",
          cover: "https://cdn.example.com/art.jpg",
          urgent: false,
          updatedAt: now,
          expiresAt: null,
        },
        reveal: { reason: "urgent", force: true, holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now, expiresAt: now + 4_000 },
        hold: { reason: "recording", updatedAt: now, expiresAt: now + 45_000 },
        demotion: null,
      },
    ],
  };

  let prefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/rich", {
    elevated: true,
    reveal: true,
    forceReveal: true,
    hold: true,
  });

  const active = mapSurfaceSnapshot(snapshot, prefs, { now, dnd: false });
  assert.equal(active.activeLine?.segments?.length, 3);
  assert.deepEqual(active.activeRevealPlugins, ["@alice/rich"]);
  const reveal = active.contributions.find((item) => item.kind === "reveal");
  assert.equal(reveal?.reveal, "always");
  const hold = active.contributions.find((item) => item.kind === "hold");
  assert.equal(hold?.reason, "plugin-surface.hold.@alice/rich");
  const card = active.contributions.find((item) => item.kind === "hoverCard");
  assert.equal(card?.category, "plugin");
  assert.equal(card?.cover, "https://cdn.example.com/art.jpg");

  const dndMapped = mapSurfaceSnapshot(snapshot, prefs, { now, dnd: true });
  assert.equal(dndMapped.contributions.some((item) => item.kind === "reveal"), false);
  assert.deepEqual(dndMapped.activeRevealPlugins, []);

  const holdOffPrefs = withPluginSurfacePref(prefs, "@alice/rich", { hold: false });
  const holdOffNoReveal = mapSurfaceSnapshot({ ...snapshot, plugins: [{ ...snapshot.plugins[0], reveal: null }] }, holdOffPrefs, { now });
  assert.equal(holdOffNoReveal.contributions.some((item) => item.kind === "hold"), false);

  const demotedPrefs = withPluginSurfaceDemotion(prefs, "@alice/rich", { reason: "consecutive-dismissals", at: now, count: 3 });
  const demotedMapped = mapSurfaceSnapshot(snapshot, demotedPrefs, { now });
  assert.equal(demotedMapped.activeLine?.lane, "background");
  assert.ok((demotedMapped.activeLine?.priority ?? 99) <= 29);
  assert.equal(demotedMapped.activeLine?.drop, undefined);
  assert.equal(demotedMapped.activeLine?.always, undefined);
  assert.equal(demotedMapped.contributions.some((item) => item.kind === "glow"), false);
  assert.equal(demotedMapped.contributions.some((item) => item.kind === "reveal"), false);
  assert.equal(demotedMapped.contributions.some((item) => item.kind === "hold"), false);

  assert.equal(isSafeSurfaceCoverUrl("data:image/png;base64,AAAA", "@alice/rich"), "data:image/png;base64,AAAA");
  assert.equal(isSafeSurfaceCoverUrl("data:image/svg+xml;base64,PHN2Zz4=", "@alice/rich"), undefined);
  assert.equal(isSafeSurfaceCoverUrl("javascript:alert(1)", "@alice/rich"), undefined);
  assert.equal(isSafeSurfaceCoverUrl("fuyu-plugin://localhost/packages/@bob/x/a.png", "@alice/rich"), undefined);
  assert.equal(isSafeSurfaceCoverUrl("fuyu-plugin://localhost/packages/@alice/rich/a.png", "@alice/rich"), "fuyu-plugin://localhost/packages/@alice/rich/a.png");
});

test("plugin surface prefs normalize legacy data, persist hold/elevated/forceReveal and demotions, and sync policy with DND", () => {
  const legacy = normalizePluginSurfacePrefs({
    allowReveal: true,
    plugins: { "@alice/old": { surface: true, glow: false, reveal: true } },
    seen: ["@alice/old"],
  });
  assert.deepEqual(legacy.demotions, {});
  assert.equal(legacy.plugins["@alice/old"]?.glow, false);

  const synced = withSyncedSurfaceDemotions(legacy, {
    "@alice/old": { reason: "consecutive-dismissals", at: 12345, count: 3 },
  });
  assert.ok(synced);
  assert.equal(synced.demotions["@alice/old"]?.count, 3);
  assert.equal(withSyncedSurfaceDemotions(synced, synced.demotions), null);

  const policy = surfacePolicyOf(synced, true);
  assert.equal(policy.dnd, true);
  assert.equal(policy.demotions["@alice/old"]?.count, 3);

  const restored = withPluginSurfaceDemotion(synced, "@alice/old", null);
  assert.deepEqual(restored.demotions, {});
});
