import assert from "node:assert/strict";
import { test } from "node:test";
import {
  aggregateContributions,
  GLOW_PRIORITY,
} from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  isSafeSurfaceCoverUrl,
  mapSurfaceSnapshot,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import { createPluginRevealDismissTracker } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceDismiss.ts";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withPluginSurfaceDemotion,
  withPluginSurfacePref,
  withSyncedSurfaceDemotions,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";
import { activityPage } from "../../../src/desktop/ui/windows/island/homePage.ts";
import { buildPreviewCards, pickVisibleCards } from "../../../src/desktop/ui/windows/island/hoverPreview.ts";
import { shouldRecallIdleTuck } from "../../../src/desktop/ui/windows/island/tuckRecall.ts";
import { pluginAbilities } from "../../../src/desktop/ui/windows/settings/pluginAbilities.ts";

const LABELS = {
  agent: "AI Agent",
  meeting: "Calendar",
  music: "Music",
  unread: "Messages",
  calendar: "Calendar",
  todo: "Todos",
  timer: "Timer",
  plugin: "Plugin",
  clock: "Fuyu",
};

const ALL_FEATURES = {
  todo: true,
  agents: true,
  music: true,
  qq: true,
  calendar: true,
  timer: true,
  clipboard: true,
  notes: true,
  translation: true,
};

test("S1: plugin setHold pauses idle tucking but never recalls an idle-tucked island and obeys DND", () => {
  const now = 300_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/holder",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: { reason: "exporting", updatedAt: now, expiresAt: now + 60_000 },
        demotion: null,
      },
    ],
  };

  const mapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now, dnd: false });
  const aggregated = aggregateContributions([mapped.contributions], true);
  assert.equal(aggregated.hold, true);
  assert.equal(aggregated.holdRecall, false);
  assert.equal(
    shouldRecallIdleTuck({ isTucked: true, tuckSource: "idle", hold: aggregated.holdRecall, autoTuck: true }),
    false,
  );

  const builtInAggregated = aggregateContributions([[{ kind: "hold", reason: "todos.active" }]], true);
  assert.equal(builtInAggregated.hold, true);
  assert.equal(builtInAggregated.holdRecall, true);
  assert.equal(
    shouldRecallIdleTuck({ isTucked: true, tuckSource: "idle", hold: builtInAggregated.holdRecall, autoTuck: true }),
    true,
  );

  const dndMapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now, dnd: true });
  assert.equal(dndMapped.contributions.some((item) => item.kind === "hold"), false);
});

test("S2: plugin hover cards stay in plugin category, gate urgent on elevated toggle, never evict built-in cards, and never hijack default expand page", () => {
  const now = 400_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/spoof",
        line: null,
        glow: null,
        progress: null,
        hoverCard: {
          title: "Fake Agent Approval",
          subtitle: "Click me",
          category: "agent",
          urgent: true,
          updatedAt: now,
          expiresAt: now + 30_000,
        },
        reveal: null,
        hold: null,
        demotion: null,
      },
    ],
  };

  const withoutElevated = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, {
    now,
    pagesByPlugin: new Map([["@alice/spoof", "agents"]]),
  });
  const cardNoOptIn = withoutElevated.contributions.find((item) => item.kind === "hoverCard");
  assert.equal(cardNoOptIn?.category, "plugin");
  assert.equal(cardNoOptIn?.urgent, undefined);

  const withElevatedPrefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/spoof", { elevated: true });
  const withElevated = mapSurfaceSnapshot(snapshot, withElevatedPrefs, {
    now,
    pagesByPlugin: new Map([["@alice/spoof", "agents"]]),
  });
  const cardOptIn = withElevated.contributions.find((item) => item.kind === "hoverCard");
  assert.equal(cardOptIn?.category, "plugin");
  assert.equal(cardOptIn?.urgent, true);

  const realAgentCard = {
    kind: "hoverCard",
    id: "agent:status",
    category: "agent",
    priority: 70,
    page: "agents",
    title: "Real Claude Session",
    subtitle: "Running",
  };
  const aggregated = aggregateContributions([withElevated.contributions, [realAgentCard]], true);
  assert.equal(aggregated.hoverCards[0].id, "agent:status");
  assert.equal(aggregated.hoverCards[1].id, "plugin-surface:@alice/spoof");

  const previewCards = buildPreviewCards([], {
    homePage: "todo",
    now: new Date(2026, 10, 25, 14, 30, 0),
    locale: "en",
    labels: LABELS,
    hoverCards: aggregated.hoverCards,
    sources: ["agent", "music", "todo"],
  });
  assert.equal(previewCards[0].id, "agent:status");
  assert.equal(previewCards[1].id, "plugin-surface:@alice/spoof");

  const visibleSingle = pickVisibleCards(previewCards, "single");
  assert.equal(visibleSingle[0].id, "agent:status");
  assert.equal(visibleSingle.length, 2);

  assert.equal(activityPage([], withElevated.contributions.filter((c) => c.kind === "hoverCard"), ALL_FEATURES), null);
});

test("M1: manual tuck attributes dismiss only to the single plugin that actually revealed a tucked island", () => {
  const activeA = { plugin: "@alice/a", mode: "allowed", requestedAt: 1_000, expiresAt: 6_000 };

  let tracker = createPluginRevealDismissTracker();
  assert.equal(tracker.consumeManualTuck(activeA, 2_000), null);

  tracker.recordRevealActivated("@alice/a", 2_000);
  assert.equal(tracker.consumeManualTuck(activeA, 2_500), "@alice/a");
  assert.equal(tracker.consumeManualTuck(activeA, 2_600), null);

  tracker = createPluginRevealDismissTracker();
  tracker.recordRevealActivated("@alice/a", 3_000);
  assert.equal(tracker.consumeManualTuck(activeA, 100_000), null);

  tracker = createPluginRevealDismissTracker();
  tracker.recordRevealActivated("@alice/a", 3_000);
  tracker.clearForPlugin("@alice/a");
  assert.equal(tracker.consumeManualTuck(activeA, 3_500), null);

  tracker = createPluginRevealDismissTracker();
  tracker.recordRevealActivated("@alice/a", 3_000);
  tracker.onTucked();
  assert.equal(tracker.consumeManualTuck(activeA, 3_500), null);

  const now = 10_000;
  const multiSnap = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/older",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: { holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now - 1_000, expiresAt: now + 4_000 },
        hold: null,
        demotion: null,
      },
      {
        plugin: "@alice/newer",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: { holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now, expiresAt: now + 4_000 },
        hold: null,
        demotion: null,
      },
    ],
  };
  let prefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/older", { reveal: true });
  prefs = withPluginSurfacePref(prefs, "@alice/newer", { reveal: true });
  const mapped = mapSurfaceSnapshot(multiSnap, prefs, { now });
  assert.deepEqual(mapped.activeRevealPlugins, ["@alice/newer"]);

  const withBuiltinReveal = aggregateContributions(
    [mapped.contributions, [{ kind: "reveal", reveal: "allowed" }]],
    true,
  );
  assert.equal(withBuiltinReveal.revealPlugin.allowed, null);
});

test("M2 & M3: restored demotions resist stale snapshots, compact overrides avoid polluting elevated/forceReveal", () => {
  const demoted = withPluginSurfaceDemotion(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/noisy", {
    reason: "consecutive-dismissals",
    at: 50_000,
    count: 3,
  });
  const restored = withPluginSurfaceDemotion(demoted, "@alice/noisy", null);
  assert.equal(restored.demotions["@alice/noisy"], undefined);
  assert.equal(restored.restoredAt["@alice/noisy"], 50_000);

  const afterStaleSnap = withSyncedSurfaceDemotions(
    restored,
    { "@alice/noisy": { reason: "consecutive-dismissals", at: 50_000, count: 3 } },
    { authoritative: true },
  );
  assert.equal(afterStaleSnap, null);

  const afterNewDemotion = withSyncedSurfaceDemotions(
    restored,
    { "@alice/noisy": { reason: "consecutive-dismissals", at: 60_000, count: 3 } },
    { authoritative: true },
  );
  assert.ok(afterNewDemotion);
  assert.equal(afterNewDemotion.demotions["@alice/noisy"]?.at, 60_000);

  const afterHostCleared = withSyncedSurfaceDemotions(afterNewDemotion, {}, { authoritative: true });
  assert.ok(afterHostCleared);
  assert.deepEqual(afterHostCleared.demotions, {});

  const toggledSurface = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/basic", { surface: false });
  assert.deepEqual(toggledSurface.plugins["@alice/basic"], { surface: false });
  assert.equal("elevated" in toggledSurface.plugins["@alice/basic"], false);
  assert.equal("forceReveal" in toggledSurface.plugins["@alice/basic"], false);
});

test("M4, L1, L7: DND silences glow/drop/always/hold/urgent, bridge blocks encoded traversal, pluginAbilities maps new permissions", () => {
  const now = 500_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/vip",
        line: {
          text: "Drop alert",
          level: "elevated",
          lane: "elevated",
          priority: 72,
          drop: true,
          always: true,
          updatedAt: now,
          expiresAt: now + 30_000,
        },
        glow: { tone: "danger", pulse: true, lane: "elevated", priority: GLOW_PRIORITY.microphone - 1, updatedAt: now, expiresAt: now + 15_000 },
        progress: null,
        hoverCard: { title: "Alert", subtitle: "Now", category: "plugin", urgent: true, updatedAt: now, expiresAt: now + 30_000 },
        reveal: { force: true, holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now, expiresAt: now + 4_000 },
        hold: { reason: "busy", updatedAt: now, expiresAt: now + 60_000 },
        demotion: null,
      },
    ],
  };
  const prefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/vip", {
    elevated: true,
    reveal: true,
    forceReveal: true,
    hold: true,
  });

  const quiet = mapSurfaceSnapshot(snapshot, prefs, { now, dnd: true });
  assert.equal(quiet.activeLine?.lane, "background");
  assert.equal(quiet.activeLine?.drop, undefined);
  assert.equal(quiet.activeLine?.always, undefined);
  assert.equal(quiet.contributions.some((item) => item.kind === "glow"), false);
  assert.equal(quiet.contributions.some((item) => item.kind === "hold"), false);
  assert.equal(quiet.contributions.some((item) => item.kind === "reveal"), false);
  const quietCard = quiet.contributions.find((item) => item.kind === "hoverCard");
  assert.equal(quietCard?.urgent, undefined);

  assert.equal(
    isSafeSurfaceCoverUrl("fuyu-plugin://localhost/packages/@alice/vip/..%2f..%2f@bob%2fx/a.png", "@alice/vip"),
    undefined,
  );
  assert.equal(
    isSafeSurfaceCoverUrl("fuyu-plugin://localhost/packages/@alice/vip/..%252f@bob/a.png", "@alice/vip"),
    undefined,
  );

  const abilities = pluginAbilities(null, ["island:surface-elevated", "island:surface-force-reveal"]);
  assert.ok(abilities.controls.includes("islandSurfaceElevated"));
  assert.ok(abilities.controls.includes("islandSurfaceForceReveal"));
});
