import assert from "node:assert/strict";
import { test } from "node:test";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withPluginSurfacePref,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";
import { aggregateContributions } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  SURFACE_BANNER_ACTION_PREFIX,
  SURFACE_BANNER_ITEM,
  SURFACE_WINGS_ITEM,
  mapSurfaceSnapshot,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";

test("N6 bridge: elevated drop/always line is suppressed during DND and recovers after DND ends within TTL", () => {
  const prefs = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/vip", { elevated: true });
  const snapshot = {
    plugins: [
      {
        plugin: "@alice/vip",
        line: {
          text: "Standup in 2m",
          level: "elevated",
          lane: "elevated",
          priority: 65,
          drop: true,
          always: true,
          updatedAt: 10_000,
          expiresAt: 40_000,
        },
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        demotion: null,
      },
    ],
    demotions: {},
    dnd: true,
    at: 10_000,
  };

  const duringDnd = mapSurfaceSnapshot(snapshot, prefs, { now: 12_000, dnd: true });
  assert.equal(duringDnd.activeLine.lane, "background");
  assert.equal(duringDnd.activeLine.drop, undefined);
  assert.equal(duringDnd.activeLine.always, undefined);

  const afterDnd = mapSurfaceSnapshot({ ...snapshot, dnd: false, at: 20_000 }, prefs, { now: 20_000, dnd: false });
  assert.equal(afterDnd.activeLine.lane, "elevated");
  assert.equal(afterDnd.activeLine.drop, true);
  assert.equal(afterDnd.activeLine.always, true);

  const expired = mapSurfaceSnapshot({ ...snapshot, dnd: false, at: 41_000 }, prefs, { now: 41_000, dnd: false });
  assert.equal(expired.activeLine, null);
});

test("bridge maps showBanner grow tiers, actions, flashWings expiry, requestPage ownership/urgent gate, and setStatus arbitration", () => {
  let prefs = DEFAULT_PLUGIN_SURFACE_PREFS_STATE;
  prefs = withPluginSurfacePref(prefs, "@bob/urgent", { urgentPage: true, status: true });
  prefs = withPluginSurfacePref(prefs, "@alice/worker", { status: true });

  const ownedPagesByPlugin = new Map([
    ["@alice/worker", new Set(["alice-page"])],
    ["@bob/urgent", new Set(["bob-page"])],
  ]);

  const snapshot = {
    plugins: [
      {
        plugin: "@alice/worker",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        banner: {
          id: "b1",
          title: "Deploy ready",
          body: "Release 1.2.3 finished",
          tone: "success",
          grow: "medium",
          actions: [
            { id: "open", label: "Open", command: "open-log", tone: "primary" },
            { id: "undo", label: "Undo", command: "rollback" },
          ],
          updatedAt: 50_000,
          expiresAt: 55_000,
        },
        wings: {
          left: { icon: "sparkles", tone: "info" },
          right: { text: "75%" },
          label: "Sync 75%",
          updatedAt: 50_000,
          expiresAt: 52_000,
        },
        pageRequest: {
          page: "bob-page",
          urgent: false,
          reason: "Spoof",
          updatedAt: 50_000,
          expiresAt: 60_000,
        },
        status: {
          state: "running",
          label: "Worker busy",
          priority: 50,
          updatedAt: 50_000,
          expiresAt: 80_000,
        },
        demotion: null,
      },
      {
        plugin: "@bob/urgent",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        banner: null,
        wings: null,
        pageRequest: {
          page: "bob-page",
          urgent: true,
          reason: "Approve deploy",
          updatedAt: 50_500,
          expiresAt: 60_500,
        },
        status: {
          state: "attention",
          label: "Needs review",
          priority: 70,
          updatedAt: 50_500,
          expiresAt: 80_500,
        },
        demotion: null,
      },
    ],
    demotions: {},
    dnd: false,
    at: 50_500,
  };

  const mapped = mapSurfaceSnapshot(snapshot, prefs, { now: 51_000, ownedPagesByPlugin });
  assert.equal(mapped.activeBanner?.title, "Deploy ready");
  assert.equal(mapped.activeBanner?.grow, "medium");
  const noticeContrib = mapped.contributions.find((c) => c.kind === "notice" && c.item === SURFACE_BANNER_ITEM);
  assert.ok(noticeContrib);
  assert.deepEqual(noticeContrib.grow, { width: 80, height: 56 });
  assert.deepEqual(mapped.actions[`${SURFACE_BANNER_ACTION_PREFIX}0`], { plugin: "@alice/worker", command: "open-log", feedbackKind: "action" });
  assert.deepEqual(mapped.actions[`${SURFACE_BANNER_ACTION_PREFIX}1`], { plugin: "@alice/worker", command: "rollback", feedbackKind: "action" });

  assert.equal(mapped.activeWings?.right?.text, "75%");
  assert.ok(mapped.contributions.some((c) => c.kind === "alert" && c.item === SURFACE_WINGS_ITEM));

  const popups = mapped.contributions.filter((c) => c.kind === "popup");
  assert.equal(popups.length, 1);
  assert.equal(popups[0].page, "bob-page");
  assert.equal(popups[0].urgent, true);
  assert.equal(popups[0].open, true);
  assert.equal(mapped.activePageRequest?.plugin, "@bob/urgent");

  const statusContrib = mapped.contributions.find((c) => c.kind === "status");
  assert.equal(statusContrib?.state, "attention");
  assert.equal(statusContrib?.label, "@bob/urgent · Needs review");
  assert.equal(statusContrib?.plugin, "@bob/urgent");

  const aggregated = aggregateContributions(
    [
      [{ kind: "status", state: "idle", label: "Idle" }, { kind: "summary", item: "messages.summary" }],
      mapped.contributions,
    ],
    true,
  );
  assert.equal(aggregated.status?.state, "attention");
  assert.equal(aggregated.status?.label, "@bob/urgent · Needs review");
  assert.equal(aggregated.summaryGrow, null);

  const afterWingsExpiry = mapSurfaceSnapshot(snapshot, prefs, { now: 52_000, ownedPagesByPlugin });
  assert.equal(afterWingsExpiry.activeWings, null);
  assert.equal(afterWingsExpiry.contributions.some((c) => c.kind === "alert"), false);

  const duringDnd = mapSurfaceSnapshot(snapshot, prefs, { now: 51_000, dnd: true, ownedPagesByPlugin });
  assert.equal(duringDnd.activeBanner, null);
  assert.equal(duringDnd.activeWings, null);
  assert.equal(duringDnd.activePageRequest, null);
  assert.equal(duringDnd.contributions.some((c) => c.kind === "status"), false);
});
