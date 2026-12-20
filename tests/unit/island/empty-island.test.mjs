import assert from "node:assert/strict";
import test from "node:test";
import {
  formatCollapsedGreeting,
  isEmptyIslandState,
  resolveEmptyIslandGreeting,
} from "../../../src/desktop/ui/windows/island/emptyIsland.ts";

test("isEmptyIslandState is true only when no widgets and no non-home feature pages exist", () => {
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu"], homePageId: "fuyu" }), true);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: [], homePageId: "fuyu" }), true);
  assert.equal(isEmptyIslandState({ widgetCount: 2, pageIds: ["fuyu"], homePageId: "fuyu" }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu", "todo"], homePageId: "fuyu" }), false);
  assert.equal(isEmptyIslandState({ widgetCount: 0, pageIds: ["fuyu", "@fuyu/weather:main"], homePageId: "fuyu" }), false);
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

test("formatCollapsedGreeting joins title and body cleanly without leading or trailing separators", () => {
  assert.equal(formatCollapsedGreeting("你好，浮屿", "选一套功能开始"), "你好，浮屿 · 选一套功能开始");
  assert.equal(formatCollapsedGreeting("你好，浮屿", ""), "你好，浮屿");
  assert.equal(formatCollapsedGreeting("", "Hi"), "Hi");
});
