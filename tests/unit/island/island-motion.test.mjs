import assert from "node:assert/strict";
import test from "node:test";
import { ISLAND_MOTIONS, islandMotionTiming, islandMotionVariables } from "../../../src/desktop/ui/lib/theme/islandMotion.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("every preset ends its height before the native side shrinks the window (600ms)", () => {
  for (const motion of ISLAND_MOTIONS) {
    for (const direction of ["open", "close"]) {
      const timing = islandMotionTiming(motion, direction);
      assert.ok(timing.height + (timing.heightDelay ?? 0) <= 560, `${motion} ${direction}`);
      assert.ok(timing.fadeDelay + timing.fade <= timing.height || motion === "none", `${motion} ${direction} fade`);
    }
  }
});

test("the spring is the website's top island both ways; smooth and fast close quicker without overshoot (C49)", () => {
  const open = islandMotionTiming("spring", "open");
  const close = islandMotionTiming("spring", "close");
  for (const key of ["width", "widthEase", "height", "radius", "ease"]) assert.equal(close[key], open[key], key);
  assert.equal(close.layer, 250);
  assert.ok(close.collapsedDelay >= 200);
  for (const motion of ["smooth", "fast"]) {
    const opening = islandMotionTiming(motion, "open");
    const closing = islandMotionTiming(motion, "close");
    assert.ok(closing.width < opening.width && closing.height < opening.height, motion);
    assert.ok(!/,\s*1\.\d+,/.test(closing.widthEase), motion);
  }
});

const points = (ease) => ease.slice("linear(".length, -1).split(",").map(Number);
const turns = (values) => values.slice(1, -1).filter((value, i) => (value - values[i]) * (values[i + 2] - value) < 0).length;

test("bouncy springs out, swings back a little and settles; its height bounces back without passing its end", () => {
  for (const direction of ["open", "close"]) {
    const timing = islandMotionTiming("bouncy", direction);
    const width = points(timing.widthEase);
    const peak = Math.max(...width);
    assert.ok(peak > 1.05 && peak < 1.2, `${direction} width out ${peak}`);
    const back = 1 - Math.min(...width.slice(width.indexOf(peak)));
    assert.ok(back > 0.005 && back < 0.03, `${direction} width back ${back}`);
    const height = points(timing.heightEase);
    assert.equal(Math.max(...height), 1, `${direction} height never past its end`);
    assert.ok(turns(height) >= 2, `${direction} height bounces`);
    assert.ok(1 - Math.min(...height.slice(height.indexOf(1))) <= 0.07, `${direction} height bounce`);
    assert.equal(width.at(-1), 1);
    assert.equal(height.at(-1), 1);
  }
  const close = islandMotionTiming("bouncy", "close");
  const width = points(close.widthEase);
  const deepest = width.indexOf(Math.max(...width)) / (width.length - 1) * close.width;
  assert.ok(close.collapsedDelay > deepest);
});

test("reduce motion keeps a short ease-out opening and closing without bounce (motion.md)", () => {
  const overshoots = (ease) => /^linear/.test(ease) || /,\s*1\.\d+,/.test(ease);
  for (const motion of ISLAND_MOTIONS) {
    for (const direction of ["open", "close"]) {
      const full = islandMotionTiming(motion, direction);
      const reduced = islandMotionTiming(motion, direction, true);
      for (const key of ["widthEase", "heightEase", "radiusEase", "ease"]) assert.ok(!overshoots(reduced[key]), `${motion} ${direction} ${key}`);
      for (const key of ["width", "height", "radius"]) {
        assert.ok(reduced[key] <= 240, `${motion} ${direction} ${key} ${reduced[key]}`);
        assert.ok(reduced[key] <= full[key], `${motion} ${direction} ${key} not longer`);
      }
      assert.ok(reduced.fade <= 160, `${motion} ${direction} fade`);
      assert.ok(reduced.fadeDelay >= 0 && reduced.fadeDelay + reduced.fade <= reduced.height || motion === "none", `${motion} ${direction} fade ends with the shell`);
      if (motion !== "none") assert.ok(reduced.height > 0, `${motion} ${direction} still animates`);
    }
    assert.ok(islandMotionTiming(motion, "close", true).height <= islandMotionTiming(motion, "open", true).height, `${motion} closes no slower`);
  }
  assert.equal(islandMotionVariables("bouncy", "open", true)["--island-motion-height-ease"], "cubic-bezier(0.22, 1, 0.36, 1)");
  assert.equal(islandMotionVariables("none", "open", true)["--island-motion-width"], "0ms");
  assert.equal(islandMotionVariables("none", "close")["--island-motion-layer"], "0ms");
});

test("the spring opening is what the island did before the setting", () => {
  const variables = islandMotionVariables("spring", "open");
  assert.equal(variables["--island-motion-width"], "550ms");
  assert.equal(variables["--island-motion-width-ease"], "cubic-bezier(0.34, 1.36, 0.5, 1)");
  assert.equal(variables["--island-motion-height"], "500ms");
  assert.equal(variables["--island-motion-fade-delay"], "120ms");
  assert.equal(variables["--island-motion-layer"], "120ms");
});

test("saved settings without the field, or with an unknown one, open with unified; a saved pop, lively or spring stays", () => {
  assert.equal(DEFAULT_SETTINGS.islandMotion, "unified");
  assert.equal(normalizeSettings({}).islandMotion, "unified");
  assert.equal(normalizeSettings({ islandMotion: "wobble" }).islandMotion, "unified");
  assert.equal(normalizeSettings({ islandMotion: "pop" }).islandMotion, "pop");
  assert.equal(normalizeSettings({ islandMotion: "lively" }).islandMotion, "lively");
  assert.equal(normalizeSettings({ islandMotion: "spring" }).islandMotion, "spring");
  assert.equal(normalizeSettings({ islandMotion: "fast" }).islandMotion, "fast");
});

const BOUNCES = ["subtle", "regular", "bouncy"];
const PANEL_TRAVEL = 306 - 36;
const WINDOW_SPARE = 24;

test("pop springs the width past its end and back; the height follows later and stays inside the window's 24px at every bounce strength", () => {
  const widthPeaks = [];
  for (const bounce of BOUNCES) {
    const open = islandMotionTiming("pop", "open", false, bounce);
    const close = islandMotionTiming("pop", "close", false, bounce);
    const width = points(open.widthEase);
    const height = points(open.heightEase);
    widthPeaks.push(Math.max(...width));
    assert.ok(open.heightDelay > 0, `${bounce} height starts later`);
    assert.ok(open.height + open.heightDelay <= 560, `${bounce} open ends before the window shrinks`);
    assert.ok(close.height + close.heightDelay <= 560, `${bounce} close ends before the window shrinks`);
    assert.ok(open.fadeDelay + open.fade <= open.height, `${bounce} fade`);
    assert.ok((Math.max(...height) - 1) * PANEL_TRAVEL <= WINDOW_SPARE, `${bounce} height out ${Math.max(...height)}`);
    assert.ok(Math.max(...points(close.heightEase)) - 1 <= 0.02, `${bounce} close dip`);
    assert.ok(Math.abs(width.at(-2) - 1) < 0.01 && Math.abs(height.at(-2) - 1) < 0.01, `${bounce} has settled by its last step`);
    assert.equal(open.contentBlur, 14);
    assert.ok(close.layer <= 60);
  }
  const [subtle, regular, bouncy] = widthPeaks;
  assert.ok(subtle > 1 && subtle < 1.05, String(subtle));
  assert.ok(regular > 1.07 && regular < 1.12, String(regular));
  assert.ok(bouncy > 1.14 && bouncy < 1.2, String(bouncy));
  const close = islandMotionTiming("pop", "close");
  assert.equal(Math.max(...points(close.widthEase)), 1);
  assert.equal(Math.max(...points(close.heightEase)), 1);
  assert.deepEqual(islandMotionTiming("pop", "open"), islandMotionTiming("pop", "open", false, "regular"));
});

test("bounce strength leaves the other presets and reduced motion alone", () => {
  for (const motion of ISLAND_MOTIONS.filter((name) => name !== "pop")) {
    for (const direction of ["open", "close"]) assert.deepEqual(islandMotionTiming(motion, direction, false, "bouncy"), islandMotionTiming(motion, direction));
  }
  assert.equal(islandMotionVariables("pop", "open", true, "bouncy")["--island-motion-width-ease"], "cubic-bezier(0.22, 1, 0.36, 1)");
});

test("saved settings without a bounce strength, or with an unknown one, use regular", () => {
  assert.equal(DEFAULT_SETTINGS.islandBounce, "regular");
  assert.equal(normalizeSettings({}).islandBounce, "regular");
  assert.equal(normalizeSettings({ islandBounce: "wild" }).islandBounce, "regular");
  assert.equal(normalizeSettings({ islandBounce: "subtle" }).islandBounce, "subtle");
  assert.equal(normalizeSettings({ islandBounce: "bouncy" }).islandBounce, "bouncy");
});

test("unified opens on SuperIsland's spring and closes with a short, quick rebound; the height stays inside the window", () => {
  const open = islandMotionTiming("unified", "open");
  const close = islandMotionTiming("unified", "close");
  for (const timing of [open, close]) {
    assert.equal(timing.width, timing.height);
    assert.equal(timing.radius, timing.height);
    assert.equal(timing.contentScale, 0.5);
  }
  const width = points(open.widthEase);
  const widthPeak = Math.max(...width);
  assert.ok(widthPeak > 1.08 && widthPeak < 1.11, `width out ${widthPeak}`);
  const peakMs = width.indexOf(widthPeak) / (width.length - 1) * open.width;
  assert.ok(peakMs > 280 && peakMs < 340, `width peak at ${peakMs}ms`);
  assert.ok((Math.max(...points(open.heightEase)) - 1) * PANEL_TRAVEL <= WINDOW_SPARE, "open height stays inside the window");
  assert.equal(open.fadeDelay, 0);
  for (const timing of [open, close]) {
    for (const key of ["widthEase", "heightEase", "radiusEase"]) assert.ok(Math.abs(points(timing[key]).at(-2) - 1) < 0.01, `${key} has settled by its last step`);
  }
  assert.ok(close.width <= 400 && close.width < open.width, "closing settles quicker than opening");
  const closeDip = Math.max(...points(close.widthEase)) - 1;
  assert.ok(closeDip > 0 && closeDip <= 0.02, `close width dips past the bar only a little ${closeDip}`);
  assert.ok(Math.max(...points(close.heightEase)) - 1 <= 0.005, "close height does not squash the bar");
});

test("motion speed scales every preset's durations and delays while keeping curves intact and within the native shrink delay (C217)", () => {
  for (const motion of ISLAND_MOTIONS) {
    for (const direction of ["open", "close"]) {
      const base = islandMotionTiming(motion, direction);
      assert.deepEqual(islandMotionTiming(motion, direction, false, "regular", 1), base, `${motion} ${direction} at 1x`);
      for (const speed of [0.5, 0.75, 1.5, 2]) {
        const scaled = islandMotionTiming(motion, direction, false, "regular", speed);
        for (const key of ["widthEase", "heightEase", "radiusEase", "ease", "contentBlur", "contentScale", "bounces"]) {
          assert.equal(scaled[key], base[key], `${motion} ${direction} ${speed}x keeps ${key}`);
        }
        for (const key of ["width", "height", "radius", "fade", "fadeDelay", "layer", "collapsedDelay", "bloom"]) {
          assert.equal(scaled[key], Math.round(base[key] / speed), `${motion} ${direction} ${speed}x ${key}`);
        }
        assert.equal(scaled.widthDelay, base.widthDelay !== undefined ? Math.round(base.widthDelay / speed) : undefined);
        assert.equal(scaled.heightDelay, base.heightDelay !== undefined ? Math.round(base.heightDelay / speed) : undefined);
        const nativeShrinkMs = Math.ceil(600 / speed);
        assert.ok(scaled.height + (scaled.heightDelay ?? 0) <= nativeShrinkMs, `${motion} ${direction} ${speed}x ends before shrink (${nativeShrinkMs}ms)`);
        assert.ok(scaled.fadeDelay + scaled.fade <= scaled.height || motion === "none", `${motion} ${direction} ${speed}x fade`);
      }
    }
  }
  const slowVars = islandMotionVariables("spring", "open", false, "regular", 0.5);
  assert.equal(slowVars["--island-motion-width"], "1100ms");
  assert.equal(slowVars["--island-motion-height"], "1000ms");
  assert.equal(slowVars["--island-motion-radius"], "900ms");
  assert.equal(slowVars["--island-motion-fade"], "500ms");
  assert.equal(slowVars["--island-motion-fade-delay"], "240ms");
  assert.equal(slowVars["--island-motion-width-ease"], "cubic-bezier(0.34, 1.36, 0.5, 1)");
  const fastVars = islandMotionVariables("unfold", "open", false, "regular", 2);
  assert.equal(fastVars["--island-motion-width"], "150ms");
  assert.equal(fastVars["--island-motion-height"], "190ms");
  assert.equal(fastVars["--island-motion-height-delay"], "45ms");
});

test("reduced motion ignores the motion speed multiplier on every preset (C217)", () => {
  for (const motion of ISLAND_MOTIONS) {
    for (const direction of ["open", "close"]) {
      const reducedBase = islandMotionTiming(motion, direction, true, "regular", 1);
      for (const speed of [0.5, 0.75, 1.5, 2]) {
        assert.deepEqual(
          islandMotionTiming(motion, direction, true, "regular", speed),
          reducedBase,
          `${motion} ${direction} reduced ignores ${speed}x`,
        );
        assert.deepEqual(
          islandMotionVariables(motion, direction, true, "regular", speed),
          islandMotionVariables(motion, direction, true, "regular", 1),
          `${motion} ${direction} reduced vars ignore ${speed}x`,
        );
      }
    }
  }
});

test("saved islandMotionSpeed defaults to 1, clamps out-of-range values and falls back on invalid inputs (C217)", () => {
  assert.equal(DEFAULT_SETTINGS.islandMotionSpeed, 1);
  assert.equal(normalizeSettings({}).islandMotionSpeed, 1);
  assert.equal(normalizeSettings({ islandMotionSpeed: 0.5 }).islandMotionSpeed, 0.5);
  assert.equal(normalizeSettings({ islandMotionSpeed: 1.5 }).islandMotionSpeed, 1.5);
  assert.equal(normalizeSettings({ islandMotionSpeed: 0.2 }).islandMotionSpeed, 0.5);
  assert.equal(normalizeSettings({ islandMotionSpeed: 4 }).islandMotionSpeed, 2);
  assert.equal(normalizeSettings({ islandMotionSpeed: Number.NaN }).islandMotionSpeed, 1);
  assert.equal(normalizeSettings({ islandMotionSpeed: "fast" }).islandMotionSpeed, 1);
});
