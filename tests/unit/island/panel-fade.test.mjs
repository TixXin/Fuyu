import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_PANEL_FADE_SETTINGS,
  ONYX_PANEL_FADE_SETTINGS,
  PANEL_FADE_PRESET_VALUES,
  PANEL_FADE_SETTING_KEYS,
  normalizePanelFadeSettings,
  panelFadePresetOf,
} from "../../../src/desktop/ui/lib/settings/panelFadeSettings.ts";
import { DEFAULT_SETTINGS, THEME_SETTING_KEYS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { BUILTIN_THEMES, builtinThemeInUse, withBuiltinTheme } from "../../../src/desktop/ui/lib/theme/builtinThemes.ts";
import {
  buildPanelFade,
  resolvePanelFadeDirection,
  samplePanelFadeCurve,
  shouldApplyPanelFade,
} from "../../../src/desktop/ui/lib/theme/panelFade.ts";
import { buildTheme, parseTheme } from "../../../src/desktop/ui/lib/theme/theme.ts";

test("panel fade returns empty string when disabled or outside scope", () => {
  assert.equal(
    buildPanelFade({
      settings: DEFAULT_PANEL_FADE_SETTINGS,
      backgroundColor: "#0d182e",
      opacity: 96,
      appearanceMode: "classic",
      isLight: false,
      edge: "top",
    }),
    "",
  );
  const expandedOnly = { ...DEFAULT_PANEL_FADE_SETTINGS, panelFade: true, panelFadeScope: "expanded" };
  assert.equal(shouldApplyPanelFade(expandedOnly, "expanded"), true);
  assert.equal(shouldApplyPanelFade(expandedOnly, "collapsed"), false);
  assert.equal(shouldApplyPanelFade(expandedOnly, "sideDock"), false);
  assert.equal(
    buildPanelFade({
      settings: expandedOnly,
      backgroundColor: "#0d182e",
      opacity: 96,
      appearanceMode: "classic",
      isLight: false,
      target: "collapsed",
    }),
    "",
  );
  const withCollapsed = { ...expandedOnly, panelFadeScope: "expandedAndCollapsed" };
  assert.equal(shouldApplyPanelFade(withCollapsed, "collapsed"), true);
  assert.equal(shouldApplyPanelFade(withCollapsed, "sideDock"), false);
  const all = { ...expandedOnly, panelFadeScope: "all" };
  assert.equal(shouldApplyPanelFade(all, "sideDock"), true);
});

test("panel fade direction auto reverses on bottom edge and stays down elsewhere", () => {
  assert.equal(resolvePanelFadeDirection("auto", "top"), "down");
  assert.equal(resolvePanelFadeDirection("auto", null), "down");
  assert.equal(resolvePanelFadeDirection("auto", "left"), "down");
  assert.equal(resolvePanelFadeDirection("auto", "right"), "down");
  assert.equal(resolvePanelFadeDirection("auto", "bottom"), "up");
  assert.equal(resolvePanelFadeDirection("down", "bottom"), "down");
  assert.equal(resolvePanelFadeDirection("up", "top"), "up");

  const enabled = { ...DEFAULT_PANEL_FADE_SETTINGS, panelFade: true };
  const topGradient = buildPanelFade({
    settings: enabled,
    backgroundColor: "#0d182e",
    opacity: 100,
    appearanceMode: "classic",
    isLight: false,
    edge: "top",
  });
  const bottomGradient = buildPanelFade({
    settings: enabled,
    backgroundColor: "#0d182e",
    opacity: 100,
    appearanceMode: "classic",
    isLight: false,
    edge: "bottom",
  });
  assert.ok(topGradient.startsWith("linear-gradient(to bottom, "));
  assert.ok(bottomGradient.startsWith("linear-gradient(to top, "));
});

test("panel fade presets, curves and appearance floor values match spec", () => {
  assert.deepEqual(PANEL_FADE_PRESET_VALUES.subtle, {
    panelFadeStart: 60,
    panelFadeEnd: 100,
    panelFadeFloor: 94,
    panelFadeFloorGlass: 70,
    panelFadeCurve: "smooth",
  });
  assert.deepEqual(PANEL_FADE_PRESET_VALUES.medium, {
    panelFadeStart: 45,
    panelFadeEnd: 96,
    panelFadeFloor: 86,
    panelFadeFloorGlass: 40,
    panelFadeCurve: "smooth",
  });
  assert.deepEqual(PANEL_FADE_PRESET_VALUES.airy, {
    panelFadeStart: 35,
    panelFadeEnd: 90,
    panelFadeFloor: 72,
    panelFadeFloorGlass: 15,
    panelFadeCurve: "easeOut",
  });

  assert.equal(panelFadePresetOf(PANEL_FADE_PRESET_VALUES.subtle), "subtle");
  assert.equal(panelFadePresetOf(PANEL_FADE_PRESET_VALUES.medium), "medium");
  assert.equal(panelFadePresetOf(PANEL_FADE_PRESET_VALUES.airy), "airy");
  assert.equal(panelFadePresetOf({ ...PANEL_FADE_PRESET_VALUES.medium, panelFadeFloor: 80 }), "custom");

  assert.ok(samplePanelFadeCurve("easeIn", 0.5) < 0.5);
  assert.ok(samplePanelFadeCurve("easeOut", 0.5) > 0.5);
  assert.equal(samplePanelFadeCurve("smooth", 0.5), 0.5);
  assert.equal(samplePanelFadeCurve("linear", 0.5), 0.5);

  const smoothGradient = buildPanelFade({
    settings: { ...DEFAULT_PANEL_FADE_SETTINGS, panelFade: true, panelFadeCurve: "smooth" },
    backgroundColor: "#000000",
    opacity: 100,
    appearanceMode: "classic",
    isLight: false,
  });
  const smoothStops = smoothGradient.match(/rgba\([^)]+\)\s+[\d.]+%/g) ?? [];
  assert.ok(smoothStops.length >= 5, `smooth curve should emit at least 5 stops, got ${smoothStops.length}`);
  assert.equal(smoothStops[0], "rgba(0, 0, 0, 1) 0%");
  assert.equal(smoothStops[smoothStops.length - 1], "rgba(0, 0, 0, 0.86) 100%");

  const glassGradient = buildPanelFade({
    settings: { ...DEFAULT_PANEL_FADE_SETTINGS, panelFade: true, ...PANEL_FADE_PRESET_VALUES.airy },
    backgroundColor: "#0a1320",
    opacity: 80,
    appearanceMode: "liquidGlass",
    isLight: false,
  });
  assert.ok(glassGradient.includes("rgba(10, 19, 32, 0.8) 0%"));
  assert.ok(glassGradient.includes("rgba(10, 19, 32, 0.12) 100%"));
});

test("panel fade custom tint uses dark and light custom colors", () => {
  const darkOnyx = buildPanelFade({
    settings: ONYX_PANEL_FADE_SETTINGS,
    backgroundColor: "#000000",
    opacity: 100,
    appearanceMode: "classic",
    isLight: false,
  });
  assert.ok(darkOnyx.includes("rgba(0, 0, 0, 1) 0%"));
  assert.ok(darkOnyx.includes("rgba(24, 27, 35, 0.86) 100%"));

  const lightOnyx = buildPanelFade({
    settings: ONYX_PANEL_FADE_SETTINGS,
    backgroundColor: "#f5f8ff",
    opacity: 100,
    appearanceMode: "classic",
    isLight: true,
  });
  assert.ok(lightOnyx.includes("rgba(245, 248, 255, 1) 0%"));
  assert.ok(lightOnyx.includes("rgba(245, 248, 255, 0.86) 100%"));
});

test("panel fade normalization clamps bounds, enforces 5% span and falls back on invalid values", () => {
  const clamped = normalizePanelFadeSettings({
    panelFade: true,
    panelFadeStart: 95,
    panelFadeEnd: 80,
    panelFadeFloor: -20,
    panelFadeFloorGlass: 150,
    panelFadeCurve: "bouncy",
    panelFadeDirection: "left",
    panelFadeTint: "rainbow",
    panelFadeTintColor: "not-a-hex",
    panelFadeTintColorLight: "#123",
    panelFadeScope: "everywhere",
  });
  assert.equal(clamped.panelFade, true);
  assert.equal(clamped.panelFadeStart, 90);
  assert.equal(clamped.panelFadeEnd, 95);
  assert.equal(clamped.panelFadeFloor, 0);
  assert.equal(clamped.panelFadeFloorGlass, 100);
  assert.equal(clamped.panelFadeCurve, "smooth");
  assert.equal(clamped.panelFadeDirection, "auto");
  assert.equal(clamped.panelFadeTint, "follow");
  assert.equal(clamped.panelFadeTintColor, "#181b23");
  assert.equal(clamped.panelFadeTintColorLight, "#f5f8ff");
  assert.equal(clamped.panelFadeScope, "expanded");

  const startNearEnd = normalizePanelFadeSettings({ panelFade: true, panelFadeStart: 88, panelFadeEnd: 90 });
  assert.equal(startNearEnd.panelFadeStart, 88);
  assert.equal(startNearEnd.panelFadeEnd, 93);
});

test("legacy onyx settings without panelFade field backfill onyx defaults while explicit off is respected", () => {
  const legacyOnyx = normalizeSettings({ uiSkin: "onyx" });
  assert.equal(legacyOnyx.panelFade, true);
  assert.equal(legacyOnyx.panelFadeStart, 45);
  assert.equal(legacyOnyx.panelFadeEnd, 96);
  assert.equal(legacyOnyx.panelFadeFloor, 86);
  assert.equal(legacyOnyx.panelFadeFloorGlass, 40);
  assert.equal(legacyOnyx.panelFadeCurve, "smooth");
  assert.equal(legacyOnyx.panelFadeDirection, "auto");
  assert.equal(legacyOnyx.panelFadeTint, "custom");
  assert.equal(legacyOnyx.panelFadeTintColor, "#181b23");
  assert.equal(legacyOnyx.panelFadeTintColorLight, "#f5f8ff");
  assert.equal(legacyOnyx.panelFadeScope, "expanded");

  const onyxOff = normalizeSettings({ uiSkin: "onyx", panelFade: false });
  assert.equal(onyxOff.panelFade, false);

  const regular = normalizeSettings({});
  assert.equal(regular.panelFade, false);
  assert.equal(regular.panelFadeTint, "follow");
});

test("panel fade settings travel with built-in themes and theme files", () => {
  for (const key of PANEL_FADE_SETTING_KEYS) {
    assert.ok(THEME_SETTING_KEYS.includes(key), `THEME_SETTING_KEYS includes ${key}`);
  }
  const onyx = withBuiltinTheme(DEFAULT_SETTINGS, "onyx");
  assert.equal(onyx.panelFade, true);
  assert.equal(onyx.panelFadeTint, "custom");
  assert.equal(builtinThemeInUse(onyx), "onyx");
  assert.equal(builtinThemeInUse({ ...onyx, panelFadeFloor: 70 }), null);
  assert.equal(withBuiltinTheme(onyx, "default").panelFade, false);
  assert.equal(BUILTIN_THEMES.onyx.panelFade?.panelFade, true);

  const custom = { ...withBuiltinTheme(DEFAULT_SETTINGS, "midnightIndigo"), panelFade: true, ...PANEL_FADE_PRESET_VALUES.airy, panelFadeDirection: "up" };
  const file = buildTheme("Faded Indigo", custom, new Date(0));
  const parsed = parseTheme(JSON.stringify(file), DEFAULT_SETTINGS);
  assert.ok("settings" in parsed);
  assert.equal(parsed.settings.panelFade, true);
  assert.equal(parsed.settings.panelFadeStart, 35);
  assert.equal(parsed.settings.panelFadeFloorGlass, 15);
  assert.equal(parsed.settings.panelFadeCurve, "easeOut");
  assert.equal(parsed.settings.panelFadeDirection, "up");
});
