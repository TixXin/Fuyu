import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { createLivePreview } = await import("../../../src/mobile/src/push/livePreview.ts");

function setup() {
  const log = [];
  let timers = [];
  let at = 0;
  let held = false;
  const native = {
    holdBackgroundTime: () => { held = true; },
    releaseBackgroundTime: () => { held = false; },
    startLiveActivity: async (payload) => { log.push(["start", payload.category, held]); return { ok: true, activityId: "a" }; },
    updateLiveActivity: async (payload) => { log.push(["update", payload.state, held]); return true; },
    endLiveActivity: async (payload) => { log.push(["end", payload.state ?? null, held]); return true; },
  };
  const preview = createLivePreview({
    desktopId: "preview",
    now: () => at,
    schedule: (run, ms) => {
      const timer = { run, at: at + ms };
      timers.push(timer);
      return () => { timers = timers.filter((item) => item !== timer); };
    },
    native,
  });
  const advance = (ms) => {
    at += ms;
    const due = timers.filter((timer) => timer.at <= at).sort((a, b) => a.at - b.at);
    timers = timers.filter((timer) => timer.at > at);
    for (const timer of due) timer.run();
  };
  const start = () => preview.startPreview({ computer: "Mac", level: "basic", demoTitle: "t", onStep() {}, onDone() { log.push(["finished"]); } });
  return { preview, start, advance, log, isHeld: () => held };
}

test("the preview keeps the app awake through every step, so it does not freeze on the lock screen", () => {
  const { start, advance, log, isHeld } = setup();
  start();
  log.length = 0;
  for (let second = 0; second < 19; second += 1) advance(1_000);
  assert.deepEqual(log, [["update", "working", true], ["update", "waiting", true], ["end", "done", true]]);
  advance(1_000);
  assert.deepEqual(log.at(-1), ["finished"]);
  assert.equal(isHeld(), false);
});

test("stopping the preview early lets the app sleep again and cancels the remaining steps", () => {
  const { preview, start, advance, log, isHeld } = setup();
  start();
  assert.equal(isHeld(), true);
  preview.stopPreview();
  assert.equal(isHeld(), false);
  log.length = 0;
  advance(30_000);
  assert.deepEqual(log, []);
});
