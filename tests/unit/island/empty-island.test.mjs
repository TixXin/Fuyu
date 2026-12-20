import assert from "node:assert/strict";
import test from "node:test";
import {
  deriveIslandHostState,
  formatCollapsedGreeting,
  getIslandFirstRunSession,
  isEmptyIslandState,
  resolveEmptyIslandGreeting,
  resolveIslandPanelView,
  setIslandFirstRunSession,
} from "../../../src/desktop/ui/windows/island/emptyIsland.ts";

test("isEmptyIslandState requires zero widgets, only home page, no saved panel items, no installed market plugins, and no host error", () => {
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu"], homePageId: "fuyu" }), true);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: [], homePageId: "fuyu" }), true);
  assert.equal(isEmptyIslandState({ widgetCount: 2, pageIds: ["fuyu"], homePageId: "fuyu" }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu", "todo"], homePageId: "fuyu" }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu", "@fuyu/weather:main"], homePageId: "fuyu" }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu"], homePageId: "fuyu", savedPanelItemCount: 1 }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu"], homePageId: "fuyu", installedMarketPluginCount: 2 }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu"], homePageId: "fuyu", hostStatus: "error" }), false);
});

test("resolveIslandPanelView preserves saved panels, surfaces host errors without empty-island guide, and allows first-run empty island without Node", () => {
  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 3,
      savedPanelItemCount: 3,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 1,
      hostStatus: "error",
      firstRun: false,
    }),
    "board",
  );

  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 0,
      savedPanelItemCount: 0,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 0,
      hostStatus: "error",
      firstRun: false,
    }),
    "host-error",
  );

  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 0,
      savedPanelItemCount: 0,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 2,
      hostStatus: "connected",
      firstRun: false,
    }),
    "empty-panel",
  );

  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 0,
      savedPanelItemCount: 0,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 0,
      hostStatus: "connecting",
      firstRun: false,
    }),
    "empty-panel",
  );

  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 0,
      savedPanelItemCount: 0,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 0,
      hostStatus: "connecting",
      firstRun: true,
    }),
    "empty-island",
  );

  assert.equal(
    resolveIslandPanelView({
      editing: false,
      panelItemCount: 0,
      savedPanelItemCount: 0,
      widgetCount: 0,
      pageIds: ["fuyu"],
      homePageId: "fuyu",
      installedMarketPluginCount: 0,
      hostStatus: "connected",
      firstRun: false,
    }),
    "empty-island",
  );
});

test("deriveIslandHostState distinguishes downloading, disabled, error, and unmocked states", () => {
  assert.deepEqual(deriveIslandHostState(null), { phase: "unknown", error: null });
  assert.deepEqual(deriveIslandHostState({ enabled: false, port: null, token: null, generation: null, node: null }), { phase: "disabled", error: null });
  assert.deepEqual(
    deriveIslandHostState({ enabled: true, port: null, token: null, generation: null, node: { state: "downloading", downloaded: 10, total: 100 } }),
    { phase: "connecting", error: null },
  );
  assert.deepEqual(
    deriveIslandHostState({ enabled: true, port: null, token: null, generation: null, node: { state: "failed", error: "mirror down", cause: "network" } }),
    { phase: "error", error: "mirror down" },
  );
  assert.deepEqual(
    deriveIslandHostState({ enabled: true, port: null, token: null, generation: null, node: { state: "ready" } }),
    { phase: "error", error: null },
  );
});

test("resolveEmptyIslandGreeting shows hello immediately on empty-island first run and respects dismissal or explicit welcome requests", () => {
  assert.deepEqual(
    resolveEmptyIslandGreeting({ firstRun: true, isEmptyIsland: true, welcome: null, dismissed: false }),
    { kind: "hello" },
  );
  assert.equal(
    resolveEmptyIslandGreeting({ firstRun: true, isEmptyIsland: false, welcome: null, dismissed: false }),
    null,
  );
  assert.equal(
    resolveEmptyIslandGreeting({ firstRun: true, isEmptyIsland: true, welcome: null, dismissed: true }),
    null,
  );
  assert.deepEqual(
    resolveEmptyIslandGreeting({ firstRun: false, isEmptyIsland: false, welcome: "ready", dismissed: true }),
    { kind: "ready" },
  );
  assert.equal(
    resolveEmptyIslandGreeting({ firstRun: false, isEmptyIsland: true, welcome: null, dismissed: false }),
    null,
  );
});

test("first-run session flag stays true after settings are written before the panel expands", () => {
  setIslandFirstRunSession(null);
  assert.equal(getIslandFirstRunSession(() => true), true);
  setIslandFirstRunSession(true);
  assert.equal(getIslandFirstRunSession(() => false), true);
  setIslandFirstRunSession(false);
  assert.equal(getIslandFirstRunSession(() => true), false);
  setIslandFirstRunSession(null);
});

test("formatCollapsedGreeting joins title and body cleanly without leading or trailing separators", () => {
  assert.equal(formatCollapsedGreeting("你好，浮屿", "选一套功能开始"), "你好，浮屿 · 选一套功能开始");
  assert.equal(formatCollapsedGreeting("你好，浮屿", ""), "你好，浮屿");
  assert.equal(formatCollapsedGreeting("", "Hi"), "Hi");
});
