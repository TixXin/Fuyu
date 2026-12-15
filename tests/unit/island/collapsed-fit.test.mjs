import assert from "node:assert/strict";
import test from "node:test";
import { createCollapsedFit, fitFloor, holdFitWidth } from "../../../src/desktop/ui/windows/island/collapsedFitStore.ts";
import { collapsedWidth } from "../../../src/desktop/ui/windows/island/collapsedWidth.ts";
import { MAX_COLLAPSED_ISLAND_WIDTH, MAX_FITTED_COLLAPSED_WIDTH, maxCollapsedIslandWidth, maxCollapsedWidthExtra, maxNotchWingWidth } from "../../../src/desktop/ui/windows/island/layout.ts";
import { AUTO_NOTCH_WING_MAX, MAX_COLLAPSED_WIDTH_EXTRA, MAX_NOTCH_WING_MAX, MIN_COLLAPSED_WIDTH_EXTRA } from "../../../src/desktop/ui/lib/settings/settingsLimits.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("a reading that changes every second settles on one width instead of following each value", () => {
  let held;
  const seen = new Set();
  for (const measured of [118, 121, 116, 124, 119, 122, 117, 125, 120, 104, 126, 105, 120]) {
    held = holdFitWidth(held, measured);
    seen.add(held);
  }
  assert.deepEqual([...seen], [120, 128]);
});

test("an item grows at once and only shrinks once it is clearly narrower", () => {
  assert.equal(holdFitWidth(120, 150), 152);
  assert.equal(holdFitWidth(152, 140), 152);
  assert.equal(holdFitWidth(152, 128), 152);
  assert.equal(holdFitWidth(152, 120), 120);
  assert.equal(holdFitWidth(undefined, 0), 0);
});

test("a declared width is the floor, so old plugins keep at least what they asked for", () => {
  assert.equal(holdFitWidth(undefined, 30, 66), 66);
  assert.equal(holdFitWidth(66, 90, 66), 96);
  assert.equal(holdFitWidth(96, 20, 66), 96);
  assert.equal(holdFitWidth(104, 20, 66), 66);
});

test("a plugin's width that is not a finite positive number, or throws, counts as no floor", () => {
  assert.equal(fitFloor(120, {}), 120);
  assert.equal(fitFloor(() => 80, {}), 80);
  for (const bad of ["120", -5, Number.NaN, Infinity, null, undefined, () => { throw new Error("boom"); }]) assert.equal(fitFloor(bad, {}), 0);
});

test("the store sums held widths plus one gap per item, tells listeners only when the sum changes, and forgets removed items", () => {
  const fit = createCollapsedFit();
  let calls = 0;
  fit.subscribe(() => { calls += 1; });
  fit.report("monitor", 121);
  fit.report("clock", 40, 66);
  assert.equal(fit.total(), 128 + 8 + 66 + 8);
  fit.report("monitor", 124);
  assert.equal(calls, 2);
  fit.drop("clock");
  assert.equal(fit.total(), 136);
  fit.drop("clock");
  assert.equal(calls, 3);
});

test("an overflow hold reports width and flips isHeld until dropped", () => {
  const fit = createCollapsedFit();
  assert.equal(fit.isHeld(), false);
  fit.report("plugin", 80);
  assert.equal(fit.isHeld(), false);
  fit.hold("overflow:hold:pill", 400);
  assert.equal(fit.isHeld(), true);
  assert.ok(fit.total() >= 400);
  fit.drop("overflow:hold:pill");
  assert.equal(fit.isHeld(), false);
});

const base = { lines: [], noticeText: null, appName: "Fuyu", showTitle: false, widthExtra: 0, peeking: false, center: false, centerWidth: 0, sideWidth: 0, viewportWidth: 820, devicePixelRatio: 1 };

test("without plugin items the collapsed width is what it was before measuring existed", () => {
  assert.equal(collapsedWidth(base), collapsedWidth({ ...base, fitWidth: 0, collapsedScale: 1 }));
  assert.equal(collapsedWidth({ ...base, sideWidth: 200 }), MAX_COLLAPSED_ISLAND_WIDTH);
});

test("plugin items widen the island past the old 340px cap, up to the shared cap", () => {
  const plain = collapsedWidth(base);
  const widened = collapsedWidth({ ...base, fitWidth: 136 });
  assert.ok(widened > MAX_COLLAPSED_ISLAND_WIDTH && Math.abs(widened - (plain + 136)) <= 4, `${plain} + 136 ≈ ${widened}`);
  assert.equal(collapsedWidth({ ...base, sideWidth: 200, fitWidth: 600 }), MAX_FITTED_COLLAPSED_WIDTH);
  assert.ok(collapsedWidth({ ...base, noticeText: "x".repeat(200), widthExtra: 180 }) <= MAX_FITTED_COLLAPSED_WIDTH);
});

test("the shared cap matches the native clamp and never exceeds what the stage window can show", () => {
  assert.equal(MAX_FITTED_COLLAPSED_WIDTH, 520);
  for (const scale of [0.75, 1, 1.4, 2, 3]) {
    const cap = maxCollapsedIslandWidth(scale);
    assert.ok(cap <= MAX_FITTED_COLLAPSED_WIDTH && cap * scale <= 820, `scale ${scale}: ${cap}`);
  }
});

const stageFor = (width, scale) => Math.ceil((width + 24) * scale + 4);

test("without widening the bar, plugin items still stop at 520 even on a wide display", () => {
  for (const widthExtra of [MIN_COLLAPSED_WIDTH_EXTRA, 0, 60, 180]) {
    for (const roomWidth of [1366, 1920, 3840]) {
      assert.equal(maxCollapsedIslandWidth(0.89, { widthExtra, roomWidth }), MAX_FITTED_COLLAPSED_WIDTH, `+${widthExtra} on ${roomWidth}`);
    }
  }
});

test("a widened bar lets plugin items grow into it, up to what the display fits", () => {
  const cap = maxCollapsedIslandWidth(1, { widthExtra: 600, roomWidth: 1920 });
  assert.equal(cap, MAX_COLLAPSED_ISLAND_WIDTH + 600);
  assert.equal(collapsedWidth({ ...base, viewportWidth: 1920, widthExtra: 600, fitWidth: 900, cap }), cap);
  const plain = collapsedWidth({ ...base, viewportWidth: 1920, widthExtra: 600, cap });
  const grown = collapsedWidth({ ...base, viewportWidth: 1920, widthExtra: 600, fitWidth: 40, cap });
  assert.ok(Math.abs(grown - (plain + 40)) <= 4 && grown < cap, `${plain} + 40 ≈ ${grown} < ${cap}`);
  for (const [scale, roomWidth] of [[0.75, 1280], [0.89, 1920], [1, 1366], [1.25, 2560], [1.4, 3840], [1.4, 820]]) {
    const widest = maxCollapsedIslandWidth(scale, { widthExtra: MAX_COLLAPSED_WIDTH_EXTRA, roomWidth });
    assert.ok(widest > MAX_FITTED_COLLAPSED_WIDTH && stageFor(widest, scale) <= roomWidth, `scale ${scale} on ${roomWidth}: ${widest}`);
    assert.equal(MAX_COLLAPSED_ISLAND_WIDTH + maxCollapsedWidthExtra(scale, { roomWidth }), widest);
    assert.equal(collapsedWidth({ ...base, viewportWidth: roomWidth, widthExtra: MAX_COLLAPSED_WIDTH_EXTRA, fitWidth: 400, cap: widest }) <= widest, true);
  }
});

test("the cap matches the native clamp: 0.89 on a 1920 display reaches 2128, like max_collapsed_width", () => {
  assert.equal(maxCollapsedIslandWidth(0.89, { widthExtra: 5000, roomWidth: 1920 }), 2128);
  assert.equal(maxCollapsedIslandWidth(1, { widthExtra: 5000, roomWidth: 2560 }), 2532);
});

test("on the taskbar the bar keeps the old 520 limit whatever the setting says", () => {
  for (const widthExtra of [0, 180, 600, 5000]) {
    assert.equal(maxCollapsedIslandWidth(0.89, { widthExtra, onTaskbar: true, roomWidth: 3840 }), MAX_FITTED_COLLAPSED_WIDTH);
  }
  assert.equal(maxCollapsedWidthExtra(0.89, { onTaskbar: true, roomWidth: 3840 }), MAX_FITTED_COLLAPSED_WIDTH - MAX_COLLAPSED_ISLAND_WIDTH);
});

test("a wide setting saved on a big display is kept as is; a smaller display only clamps what is drawn", () => {
  assert.equal(normalizeSettings({ collapsedWidthExtra: 1500 }).collapsedWidthExtra, 1500);
  assert.equal(normalizeSettings({ collapsedWidthExtra: 99999 }).collapsedWidthExtra, MAX_COLLAPSED_WIDTH_EXTRA);
  const small = maxCollapsedIslandWidth(1, { widthExtra: 1500, roomWidth: 1280 });
  assert.ok(small < MAX_COLLAPSED_ISLAND_WIDTH + 1500 && stageFor(small, 1) <= 1280, String(small));
});

test("notch wing cap grows up to what the display fits and matches native max_collapsed_width", () => {
  for (const [scale, roomWidth, notchWidth] of [
    [0.75, 1280, 180],
    [1, 1512, 180],
    [1.11, 1512, 180],
    [1, 1920, 240],
    [1.4, 2560, 200],
  ]) {
    const wingCap = maxNotchWingWidth(scale, { notchWidth, roomWidth });
    assert.ok(wingCap > AUTO_NOTCH_WING_MAX, `scale ${scale} on ${roomWidth}: ${wingCap}`);
    const total = Math.ceil(notchWidth / scale) + 2 * wingCap;
    assert.ok(stageFor(total, scale) <= roomWidth, `stage ${stageFor(total, scale)} <= ${roomWidth}`);
  }
  assert.equal(normalizeSettings({ notchWingMax: 420 }).notchWingMax, 420);
  assert.equal(normalizeSettings({ notchWingMax: 99999 }).notchWingMax, MAX_NOTCH_WING_MAX);
  const smallNotchCap = maxNotchWingWidth(1, { notchWidth: 240, roomWidth: 820 });
  assert.ok(smallNotchCap < 420 && smallNotchCap >= AUTO_NOTCH_WING_MAX, String(smallNotchCap));
});
