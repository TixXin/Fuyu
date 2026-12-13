import assert from "node:assert/strict";
import test from "node:test";
import { activePause, normalizeNoticePause, startPause } from "../../../src/desktop/ui/lib/notice-pause/noticePause.ts";
import { recalledValues } from "../../../src/desktop/ui/lib/notice-pause/sourceMemory.ts";
import { notifyUnlessGameQuiet, NO_GAME_QUIET } from "../../../src/desktop/ui/features/todos/gameQuiet.ts";

const at = (day, hour, minute = 0) => new Date(2026, 11, day, hour, minute).getTime();

test("a pause ends after an hour, at the next 8 in the morning, or never", () => {
  assert.equal(startPause("hour", at(12, 14, 20)).until, at(12, 15, 20));
  assert.equal(startPause("morning", at(12, 14)).until, at(13, 8));
  assert.equal(startPause("morning", at(12, 2)).until, at(12, 8));
  assert.equal(startPause("morning", at(12, 8)).until, at(13, 8));
  const hour = startPause("hour", at(12, 14));
  assert.equal(activePause(hour, at(12, 14, 59)), hour);
  assert.equal(activePause(hour, at(12, 15)), null);
  assert.ok(activePause(startPause("always", at(12, 14)), at(30, 14)));
});

test("a damaged pause never silences anything", () => {
  for (const broken of [null, 1, "always", {}, { choice: "week", until: 1 }, { choice: "hour", until: null }, { choice: "hour", until: "soon" }]) assert.equal(normalizeNoticePause(broken), null);
});

test("turning a source back on restores what was on, and falls back to the defaults", () => {
  const defaults = { timed: true, deadline: true, minutes: 15 };
  assert.deepEqual(recalledValues({ timed: false, deadline: true, minutes: 5, other: 1 }, defaults), { timed: false, deadline: true, minutes: 5 });
  assert.deepEqual(recalledValues({ timed: "no", minutes: null }, defaults), defaults);
  assert.deepEqual(recalledValues(undefined, defaults), defaults);
});

test("a todo sends no desktop notification while alerts are paused", async () => {
  const store = new Map([["fuyu-notice-pause", JSON.stringify({ choice: "always", until: null })]]);
  globalThis.window = { localStorage: { getItem: (key) => store.get(key) ?? null } };
  try {
    let sent = 0;
    const reads = { fullscreen: async () => ({ active: false }), app: async () => null };
    const send = () => notifyUnlessGameQuiet(NO_GAME_QUIET, reads, async () => { sent += 1; });
    assert.equal(await send(), false);
    store.clear();
    assert.equal(await send(), true);
    assert.equal(sent, 1);
  } finally {
    delete globalThis.window;
  }
});
