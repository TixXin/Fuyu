import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { build, installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import {
  DEFAULT_SETTINGS,
  FONT_MAX,
  FONT_MIN,
  MAX_SCRIPTS,
  METHODS,
  SPEED_MAX,
  SPEED_MIN,
  activeScriptOf,
  advanceScroll,
  countScriptUnits,
  estimateDurationSec,
  estimateScrollPx,
  fitsWithoutScrolling,
  formatDuration,
  moveScript,
  normalizeSettings,
  normalizeStored,
  sampleScripts,
  scrollDurationSec,
  stepFontSize,
  stepSpeed,
  viewportHeightPx,
} from "../../../plugins/v3/official/teleprompter/src/model.ts";
import { notePlayback, noteProgress } from "../../../plugins/v3/official/teleprompter/src/resume.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/teleprompter", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-teleprompter-test-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("normalizeSettings clamps numeric bounds and fills defaults for missing fields", () => {
  const partial = normalizeSettings({ speed: 500, fontSize: 4, showInBar: true });
  assert.equal(partial.speed, SPEED_MAX);
  assert.equal(partial.fontSize, FONT_MIN);
  assert.equal(partial.showInBar, true);
  assert.equal(partial.pauseOnHover, DEFAULT_SETTINGS.pauseOnHover);
  assert.equal(partial.visibleLines, DEFAULT_SETTINGS.visibleLines);
  assert.equal(partial.align, DEFAULT_SETTINGS.align);

  const low = normalizeSettings({ speed: -10, fontSize: 99, visibleLines: 99, lineHeight: "huge", countdownSec: 9 });
  assert.equal(low.speed, SPEED_MIN);
  assert.equal(low.fontSize, FONT_MAX);
  assert.equal(low.visibleLines, DEFAULT_SETTINGS.visibleLines);
  assert.equal(low.lineHeight, DEFAULT_SETTINGS.lineHeight);
  assert.equal(low.countdownSec, DEFAULT_SETTINGS.countdownSec);

  assert.equal(stepSpeed(SPEED_MIN, -1), SPEED_MIN);
  assert.equal(stepSpeed(SPEED_MAX, 1), SPEED_MAX);
  assert.equal(stepFontSize(FONT_MIN, -1), FONT_MIN);
  assert.equal(stepFontSize(FONT_MAX, 1), FONT_MAX);
});

test("advanceScroll accumulates sub-pixel motion, clamps frame spikes, stops at end or loops", () => {
  const slow = advanceScroll(0, 400, 12, 8, false);
  assert.ok(slow.positionPx > 0 && slow.positionPx < 0.2);
  assert.equal(slow.reachedEnd, false);

  const spiked = advanceScroll(10, 1000, 40, 5000, false);
  assert.equal(spiked.positionPx, 20);
  assert.equal(spiked.reachedEnd, false);

  const stopEnd = advanceScroll(98, 100, 40, 100, false);
  assert.equal(stopEnd.positionPx, 100);
  assert.equal(stopEnd.progress, 1);
  assert.equal(stopEnd.reachedEnd, true);

  const looped = advanceScroll(98, 100, 40, 100, true);
  assert.equal(looped.reachedEnd, false);
  assert.ok(looped.positionPx >= 0 && looped.positionPx < 10);

  const empty = advanceScroll(0, 0, 32, 16, false);
  assert.equal(empty.positionPx, 0);
  assert.equal(empty.reachedEnd, true);
});

function secondsToScroll(distancePx, speed) {
  let positionPx = 0;
  for (let ms = 16; ; ms += 16) {
    const step = advanceScroll(positionPx, distancePx, speed, 16, false);
    if (step.reachedEnd) return ms / 1000;
    positionPx = step.positionPx;
  }
}

test("the estimated duration is how long the script takes to scroll, not to read aloud", () => {
  for (const speed of [SPEED_MIN, 32, 68, SPEED_MAX]) {
    for (const distancePx of [90, 240, 2400]) {
      assert.ok(Math.abs(scrollDurationSec(distancePx, speed) - secondsToScroll(distancePx, speed)) <= 0.6, `${distancePx} px at ${speed} px/s`);
    }
  }
  const [intro] = sampleScripts(true, 0);
  const seconds = (settings) => estimateDurationSec(intro.body, { ...DEFAULT_SETTINGS, ...settings });
  assert.ok(seconds({}) >= 6 && seconds({}) <= 10, `7.5 s on a real Mac, estimated ${seconds({})}`);
  assert.ok(seconds({ speed: SPEED_MIN }) >= 17 && seconds({ speed: SPEED_MIN }) <= 26, `21 s on a real Mac, estimated ${seconds({ speed: SPEED_MIN })}`);
  assert.ok(seconds({ fontSize: 22 }) > seconds({}) * 1.3, "bigger text takes longer to scroll");
  assert.equal(estimateScrollPx("  \n ", DEFAULT_SETTINGS), 0);
  assert.equal(scrollDurationSec(0, 32), 0);
});

test("a script that fits on screen is told apart from an empty one and from one that scrolls", () => {
  const fits = (body, settings = {}) => fitsWithoutScrolling(body, estimateDurationSec(body, { ...DEFAULT_SETTINGS, ...settings }));
  assert.equal(fits("大家好，欢迎来到今天的分享。"), true);
  assert.equal(fits("字".repeat(80)), true);
  assert.equal(fits("字".repeat(80), { fontSize: FONT_MAX }), false);
  assert.equal(fits(sampleScripts(true, 0)[0].body), false);
  assert.equal(fits("  \n "), false);
});

test("script metrics, reordering, and stored normalization handle mixed CJK/English content", () => {
  assert.equal(countScriptUnits("大家好 Hello world 2026"), 6);
  assert.equal(countScriptUnits("   "), 0);
  assert.equal(formatDuration(75), "1:15");
  assert.ok(viewportHeightPx(DEFAULT_SETTINGS) > 100);

  const stored = normalizeStored({
    scripts: [
      { id: "a", title: "First", body: "Line 1\r\nLine 2" },
      { id: "a", title: "Duplicate", body: "ignored" },
      { id: "b", title: "Second", body: "Body" },
    ],
    activeId: "missing",
  });
  assert.deepEqual(
    stored.scripts.map((s) => s.id),
    ["a", "b"],
  );
  assert.equal(stored.scripts[0].body, "Line 1\nLine 2");
  assert.equal(stored.activeId, "a");
  assert.equal(activeScriptOf(stored.scripts, "b")?.id, "b");

  const moved = moveScript(stored.scripts, "b", 0);
  assert.deepEqual(
    moved.map((s) => s.id),
    ["b", "a"],
  );
});

test("@fuyu/teleprompter host manages scripts, settings, playback commands, and persistence", async () => {
  const outDir = join(scratch, "built");
  const packDir = join(scratch, "packed");
  const hostDir = join(scratch, "host-data");
  mkdirSync(hostDir, { recursive: true });

  const packed = await pack(PLUGIN_DIR, { official: true, outDir, packDir });
  const installed = installPackage(packed.file, {
    dir: hostDir,
    source: "market",
    official: true,
    expectedSha256: packed.sha256,
  });
  assert.equal(installed.id, "@fuyu/teleprompter");

  let host = await startHost({ dir: hostDir, appVersion: "0.4.0" });
  const call = (method, params) => host.ctx.clients.call("@fuyu/teleprompter", method, params);
  try {
    await host.settle();
    const initial = await call(METHODS.snapshot);
    assert.equal(initial.sample, true);
    assert.equal(initial.scripts.length, 2);
    assert.equal(initial.settings.showInBar, false);
    assert.equal(initial.playback.playing, false);

    const added = await call(METHODS.add, { title: "Launch Keynote", body: "Hello everyone.\nWelcome." });
    assert.equal(added.sample, false);
    assert.equal(added.scripts.length, 3);
    const createdId = added.playback.activeId;
    assert.ok(createdId);

    const updated = await call(METHODS.update, { id: createdId, title: "Keynote v2", body: "Updated body" });
    assert.equal(updated.scripts.find((s) => s.id === createdId)?.title, "Keynote v2");

    const tuned = await call(METHODS.setSettings, { speed: 54, fontSize: 20, showInBar: true, mirror: true });
    assert.equal(tuned.settings.speed, 54);
    assert.equal(tuned.settings.fontSize, 20);
    assert.equal(tuned.settings.showInBar, true);
    assert.equal(tuned.settings.mirror, true);

    const playing = await call(METHODS.setPlaying, { playing: true });
    assert.equal(playing.playback.playing, true);
    const atEnd = await call(METHODS.setProgress, { progress: 1, playing: false });
    assert.equal(atEnd.playback.progress, 1);
    assert.equal(atEnd.playback.playing, false);

    const restarted = await call(METHODS.setPlaying, { playing: true });
    assert.equal(restarted.playback.playing, true);
    assert.equal(restarted.playback.progress, 0);
    assert.ok(restarted.playback.revision > atEnd.playback.revision);

    const reset = await call(METHODS.reset);
    assert.equal(reset.playback.playing, false);
    assert.equal(reset.playback.progress, 0);

    const dataDir = join(hostDir, "data", "@fuyu", "teleprompter");
    assert.equal(existsSync(join(dataDir, "config.json")), true);
    assert.equal(existsSync(join(dataDir, "scripts.json")), true);
    const savedConfig = JSON.parse(readFileSync(join(dataDir, "config.json"), "utf8"));
    assert.equal(savedConfig.speed, 54);

    const afterRemove = await call(METHODS.remove, { id: createdId });
    assert.equal(afterRemove.scripts.length, 2);
    assert.notEqual(afterRemove.playback.activeId, createdId);

    await host.stop();
    host = null;

    writeFileSync(join(dataDir, "config.json"), `${JSON.stringify({ speed: 44 })}\n`, "utf8");
    host = await startHost({ dir: hostDir, appVersion: "0.4.0" });
    await host.settle();
    const reloaded = await host.ctx.clients.call("@fuyu/teleprompter", METHODS.snapshot);
    assert.equal(reloaded.settings.speed, 44);
    assert.equal(reloaded.settings.fontSize, DEFAULT_SETTINGS.fontSize);
    assert.equal(reloaded.scripts.length, 2);
    assert.ok(MAX_SCRIPTS === 50);
  } finally {
    if (host) await host.stop();
  }
});

test("@fuyu/teleprompter pops the script out into its own window and back, and notices when the user closes it", async (t) => {
  const built = await build(PLUGIN_DIR, { official: true, outDir: join(scratch, "built-window") });
  const host = await createTestHost({ plugin: built.outDir });
  t.after(() => host.stop());
  await host.idle();
  host.expectStatus("running");

  const before = await host.call(METHODS.snapshot, null, { window: "island" });
  assert.equal(before.canPopOut, true);
  assert.equal(before.windowOpen, false);

  const popped = await host.call(METHODS.popOut, null, { window: "island" });
  assert.equal(popped.windowOpen, true);
  const [window] = await host.windows();
  assert.equal(window?.id, "prompter");
  assert.equal(window?.alwaysOnTop, true);
  host.expectPublished("teleprompter:changed", { windowOpen: true });

  const pointerAfter = async (type, extra) => {
    await host.windowEvent("prompter", type, extra);
    await host.idle();
    return (await host.call(METHODS.snapshot)).pointer;
  };
  assert.equal((await host.call(METHODS.snapshot)).pointer, undefined, "a Fuyu that never reports the pointer changes nothing");
  await pointerAfter("focused", { focused: true });
  assert.equal(await pointerAfter("pointer", { inside: true }), "inside", "the page sees the pointer itself while its window has focus");
  assert.equal(await pointerAfter("focused", { focused: false }), "inside", "a pointer resting on the play button does not stop the script when another app comes to the front");
  assert.equal(await pointerAfter("pointer", { inside: false }), "outside");
  assert.equal(await pointerAfter("pointer", { inside: true }), "hovering");
  assert.equal(await pointerAfter("focused", { focused: true }), "inside", "a click hands over to the page");
  await pointerAfter("focused", { focused: false });
  await pointerAfter("pointer", { inside: false });
  await pointerAfter("pointer", { inside: true });

  await host.windowEvent("prompter", "closed");
  await host.idle();
  host.expectPublished("teleprompter:changed", { windowOpen: false });
  assert.equal((await host.call(METHODS.snapshot)).pointer, undefined, "the next window starts fresh");

  await host.call(METHODS.popOut, null, { window: "island" });
  const back = await host.call(METHODS.popIn, null, { window: "island" });
  assert.equal(back.windowOpen, false);
  assert.deepEqual(await host.windows(), []);
});

test("@fuyu/teleprompter keeps its window and its place in the script when it starts again", async () => {
  const id = "@fuyu/teleprompter";
  const hostDir = join(scratch, "host-restart");
  mkdirSync(hostDir, { recursive: true });
  const packed = await pack(PLUGIN_DIR, { official: true, outDir: join(scratch, "built-restart"), packDir: join(scratch, "packed-restart") });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  let parked = null;
  let claimed = () => {};
  const claiming = new Promise((resolve) => (claimed = resolve));
  const handlers = new Map();
  const rpc = {
    handle: (method, answer) => handlers.set(method, answer),
    notify() {},
    async call(method, params) {
      if (method === "pluginKernel.windowOpen") return ((parked = params.spec), { ...params.spec, interactiveRects: [] });
      if (method === "pluginKernel.windowClaim" && parked) await claiming;
      if (method === "pluginKernel.windowClaim") return { windows: parked?.revision === params.revision ? [{ ...parked, interactiveRects: [] }] : [] };
      return {};
    },
  };
  const run = async () => {
    const host = await startHost({ dir: hostDir, appVersion: "0.4.0", rpc });
    await host.settle();
    const published = [];
    host.ctx.clients.onMessage(({ topic, data }) => topic === "teleprompter:changed" && published.push(data));
    return { host, published, call: (method, params) => host.ctx.clients.call(id, method, params, "plugin-window") };
  };

  const first = await run();
  const popped = await first.call(METHODS.popOut);
  await first.call(METHODS.setSettings, { countdownSec: 3 });
  await first.call(METHODS.setPlaying, { playing: true });
  const before = await first.call(METHODS.setProgress, { progress: 0.4 });
  assert.equal(notePlayback(before.instance, before.playback), null);
  noteProgress(0.42);
  await first.host.stop();

  const second = await run();
  claimed();
  try {
    for (let round = 0; round < 100 && !(await second.call(METHODS.snapshot)).windowOpen; round += 1) await new Promise((resolve) => setTimeout(resolve, 20));
    const after = await second.call(METHODS.snapshot);
    assert.equal(after.windowOpen, true, "the island page offers to bring the window back");
    assert.equal(second.published.some(({ windowOpen }) => windowOpen), true, "the island page is told");
    assert.notEqual(after.instance, popped.instance);

    const told = async (event) => {
      await handlers.get("windowEvent")({ pluginId: id, windowId: "prompter", ...event });
      return (await second.call(METHODS.snapshot)).pointer;
    };
    await told({ type: "focused", focused: false });
    assert.equal(await told({ type: "pointer", inside: true }), "hovering", "a pointer resting on the window still pauses the script");
    await told({ type: "focused", focused: true });
    assert.equal(await told({ type: "pointer", inside: true }), "inside", "a window that kept its focus can be played by clicking");

    const lost = notePlayback(after.instance, after.playback);
    assert.deepEqual(lost, { activeId: before.playback.activeId, playing: true, progress: 0.42 });
    const resumed = await second.call(METHODS.resume, lost);
    assert.deepEqual([resumed.playback.playing, resumed.playback.progress, resumed.playback.resumed], [true, 0.42, true]);
    assert.ok(resumed.playback.revision > after.playback.revision);
    assert.equal(notePlayback(resumed.instance, resumed.playback), null);

    const again = await second.call(METHODS.resume, { ...lost, progress: 0.1 });
    assert.equal(again.playback.progress, 0.42, "a script that already moved on is left alone");
    assert.equal((await second.call(METHODS.setPlaying, { playing: true })).playback.resumed, false);
    assert.equal((await second.call(METHODS.popIn)).windowOpen, false);
  } finally {
    await second.host.stop();
  }
});
