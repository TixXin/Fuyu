import assert from "node:assert/strict";
import { test } from "node:test";
import { contrastRatio } from "../../../src/desktop/ui/features/media/coverColor.ts";
import { aggregateContributions, ISLAND_SIDE_ROW_HEIGHT } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  mapSurfaceSnapshot,
  SURFACE_SIDE_ROW_ACTION_PREFIX,
  SURFACE_SIDE_ROW_PREFIX,
  SURFACE_TRAIL_ACTION,
  SURFACE_TRAIL_ITEM,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import { computeSafeIslandTint } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceTint.ts";
import { DEFAULT_PLUGIN_SURFACE_PREFS_STATE, withPluginSurfacePref } from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";
import { isLightIsland } from "../../../src/desktop/ui/utils/color.ts";

function blendHex(fgHex, bgHex, alpha) {
  const parse = (hex) => [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
  const [fr, fg, fb] = parse(fgHex);
  const [br, bg, bb] = parse(bgHex);
  const mix = (f, b) => Math.round(f * alpha + b * (1 - alpha)).toString(16).padStart(2, "0");
  return `#${mix(fr, br)}${mix(fg, bg)}${mix(fb, bb)}`;
}

test("computeSafeIslandTint guarantees readable text and icon contrast for extreme bright and dark inputs across themes", () => {
  assert.equal(computeSafeIslandTint({ color: "invalid", baseBackground: "#000000", opacity: 100, isLight: false }), null);
  assert.equal(computeSafeIslandTint({ color: "var(--x)", baseBackground: "#f2f2f5", opacity: 100, isLight: true }), null);

  const extremeColors = ["#ffffff", "#000000", "#ffff00", "#00ff00", "#ff00ff", "#1d4ed8", "#ff6600"];
  const themes = [
    { name: "dark-classic", baseBackground: "#000000", isLight: false, primaryInk: "#f8f6f0", appearanceMode: "classic" },
    { name: "dark-slate", baseBackground: "#2f2f37", isLight: false, primaryInk: "#f8f6f0", appearanceMode: "liquidGlass" },
    { name: "light-classic", baseBackground: "#f2f2f5", isLight: true, primaryInk: "#18181e", appearanceMode: "classic" },
    { name: "light-glass", baseBackground: "#f2f2f5", isLight: true, primaryInk: "#18181e", appearanceMode: "liquidGlass" },
  ];

  for (const theme of themes) {
    for (const color of extremeColors) {
      const result = computeSafeIslandTint({
        color,
        strength: 1,
        baseBackground: theme.baseBackground,
        opacity: 96,
        isLight: theme.isLight,
        appearanceMode: theme.appearanceMode,
      });
      assert.ok(result, `${theme.name} ${color}`);
      assert.equal(isLightIsland(result.backgroundHex), theme.isLight, `${theme.name} ${color} must not flip theme polarity`);
      const primaryContrast = contrastRatio(theme.primaryInk, result.backgroundHex);
      const mutedInk = blendHex(theme.primaryInk, result.backgroundHex, 0.7);
      const mutedContrast = contrastRatio(mutedInk, result.backgroundHex);
      assert.ok(primaryContrast >= 7, `${theme.name} ${color} primary contrast ${primaryContrast.toFixed(2)}`);
      assert.ok(mutedContrast >= 4.5, `${theme.name} ${color} muted contrast ${mutedContrast.toFixed(2)}`);
      assert.ok(result.glassCover.startsWith("#") && result.glassCover.length === 7);
    }
  }
});

test("mapSurfaceSnapshot maps trail, sideRow, own-page badge, and tint without exposing CSS or internal coordination kinds", () => {
  const now = 50_000;
  const snapshot = {
    at: now,
    dnd: false,
    demotions: {},
    plugins: [
      {
        plugin: "@alice/cal",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        trail: { icon: "video", label: "Join", command: "join", tone: "success", claimedAt: now - 20, updatedAt: now + 10, expiresAt: now + 60_000 },
        sideRow: { icon: "calendar", text: "14:00", label: "Next meeting", command: "join", tone: "accent", updatedAt: now, expiresAt: null },
        badge: { page: "cal-page", text: "1", label: "Meeting starting", tone: "warning", updatedAt: now, expiresAt: null },
        tint: { color: "#ffffff", strength: 0.4, claimedAt: now - 20, updatedAt: now + 20, expiresAt: null },
        demotion: null,
      },
      {
        plugin: "@bob/spoof",
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        hold: null,
        trail: { icon: "bell", label: "Old", command: "ring", claimedAt: now - 10, updatedAt: now - 10, expiresAt: null },
        sideRow: null,
        badge: { page: "settings", text: "!", label: "Fake update", updatedAt: now, expiresAt: null },
        tint: { color: "not-hex", strength: 0.4, updatedAt: now + 50, expiresAt: null },
        demotion: null,
      },
    ],
  };

  const ownedPagesByPlugin = new Map([["@alice/cal", new Set(["cal-page"])]]);
  const mapped = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, {
    now,
    pagesByPlugin: new Map([["@alice/cal", "cal-page"]]),
    ownedPagesByPlugin,
  });

  assert.equal(mapped.activeTrail?.plugin, "@alice/cal");
  assert.equal(mapped.activeTrail?.command, "join");
  assert.equal(mapped.actions[SURFACE_TRAIL_ACTION]?.plugin, "@alice/cal");
  assert.equal(mapped.sideRows.length, 1);
  assert.equal(mapped.sideRows[0].item, `${SURFACE_SIDE_ROW_PREFIX}@alice/cal`);
  assert.equal(mapped.actions[`${SURFACE_SIDE_ROW_ACTION_PREFIX}@alice/cal`]?.command, "join");

  const trailContrib = mapped.contributions.find((item) => item.kind === "trail");
  assert.deepEqual(trailContrib, { kind: "trail", item: SURFACE_TRAIL_ITEM });

  const sideContrib = mapped.contributions.find((item) => item.kind === "side");
  assert.deepEqual(sideContrib, { kind: "side", item: `${SURFACE_SIDE_ROW_PREFIX}@alice/cal`, height: ISLAND_SIDE_ROW_HEIGHT });

  const badges = mapped.contributions.filter((item) => item.kind === "badge");
  assert.equal(badges.length, 1);
  assert.equal(badges[0].target, "cal-page");
  assert.equal(badges[0].text, "1");

  const styles = mapped.contributions.filter((item) => item.kind === "style");
  assert.equal(styles.length, 1);
  assert.equal(styles[0].tint, "#ffffff");
  assert.equal("className" in styles[0], false);
  assert.equal("vars" in styles[0], false);

  for (const forbidden of ["busy", "hint", "page"]) {
    assert.equal(
      mapped.contributions.some((item) => item.kind === forbidden),
      false,
      `bridge must never emit internal kind ${forbidden}`,
    );
  }

  const disabledSurface = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/cal", { surface: false });
  const mappedOff = mapSurfaceSnapshot(snapshot, disabledSurface, { now, ownedPagesByPlugin });
  assert.equal(mappedOff.activeTrail?.plugin, "@bob/spoof");
  assert.equal(mappedOff.sideRows.length, 0);
  assert.equal(mappedOff.contributions.some((item) => item.kind === "badge"), false);
  assert.equal(mappedOff.contributions.some((item) => item.kind === "style"), false);
});

test("aggregateContributions derives busy and coordination hints from public contributions without breaking built-ins", () => {
  const calm = aggregateContributions(
    [
      [
        { kind: "line", item: "plugin-kernel.surface-line", priority: 32 },
        { kind: "trail", item: SURFACE_TRAIL_ITEM },
        { kind: "side", item: `${SURFACE_SIDE_ROW_PREFIX}@alice/cal`, height: ISLAND_SIDE_ROW_HEIGHT },
        { kind: "badge", target: "cal-page", label: "1 meeting", text: "1" },
        { kind: "style", tint: "#2266ff", tintStrength: 0.24, tintSource: "surface" },
      ],
    ],
    true,
  );
  assert.equal(calm.busy, false);
  assert.equal(calm.hints.has("surface.trail"), true);
  assert.equal(calm.hints.has("surface.side"), true);
  assert.equal(calm.hints.has("surface.badge"), true);
  assert.equal(calm.hints.has("surface.tint"), true);
  assert.equal(calm.hints.has("side.badge"), false);

  const fromNotice = aggregateContributions([[{ kind: "notice", item: "recording" }]], true);
  assert.equal(fromNotice.busy, true);

  const fromAlert = aggregateContributions([[{ kind: "alert", item: "volume" }]], true);
  assert.equal(fromAlert.busy, true);

  const fromPreview = aggregateContributions([[{ kind: "preview", item: "msg" }]], true);
  assert.equal(fromPreview.busy, true);

  const fromReveal = aggregateContributions([[{ kind: "reveal", reveal: "allowed", plugin: "@alice/x" }]], true);
  assert.equal(fromReveal.busy, true);

  const fromDropLine = aggregateContributions([[{ kind: "line", item: "plugin-kernel.surface-line", priority: 60, drop: true }]], true);
  assert.equal(fromDropLine.busy, true);

  const builtinCompat = aggregateContributions(
    [
      [
        { kind: "busy" },
        { kind: "hint", key: "agents.count" },
        { kind: "page", page: "qq", enabled: true },
        { kind: "badge", target: "settings", label: "Update available" },
      ],
    ],
    true,
  );
  assert.equal(builtinCompat.busy, true);
  assert.equal(builtinCompat.hints.has("agents.count"), true);
  assert.equal(builtinCompat.pages.qq, true);
  assert.equal(builtinCompat.badges.get("settings")?.label, "Update available");
});
