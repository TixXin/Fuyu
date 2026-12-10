import assert from "node:assert/strict";
import test from "node:test";
import { gazeOffset, petMoodOf, petRow, petSheetRows, petSpriteLayout } from "../../../src/desktop/ui/features/center-pattern/patterns.ts";
import {
  PET_DONE_HOLD_MS,
  centerConfig,
  centerPatternChoice,
  centerPatternSize,
  petChoices,
  petMoodChangesAt,
  centerMoodFor,
  storedCenterValue,
} from "../../../src/desktop/ui/features/center-pattern/centerSettings.ts";

test("pet moods map to petdex rows and their frame counts", () => {
  assert.deepEqual(petRow("idle"), { row: 0, frames: 6, durationMs: 1100 });
  assert.equal(petRow("running").row, 7);
  assert.equal(petRow("waiting").row, 6);
  assert.equal(petRow("failed").row, 5);
  assert.equal(petRow("failed").frames, 8);
  assert.equal(petRow("done").row, 3);
  assert.equal(petRow("nonsense").row, 0, "unknown moods fall back to idle");
});

test("sheet rows come from the pixel size, at any clean scale", () => {
  assert.equal(petSheetRows(1536, 1872), 9);
  assert.equal(petSheetRows(1536, 2288), 11);
  assert.equal(petSheetRows(768, 936), 9);
  assert.equal(petSheetRows(1536, 1536), null);
  assert.equal(petSheetRows(0, 0), null);
  assert.equal(petSheetRows(Number.NaN, 10), null);
});

test("the sprite layout shifts to the row and steps across its frames", () => {
  assert.deepEqual(petSpriteLayout("idle", 9), { rowShift: -0, loopShift: -75, frames: 6, durationMs: 1100 });
  const running = petSpriteLayout("running", 9);
  assert.ok(Math.abs(running.rowShift - (-700 / 9)) < 1e-9);
  assert.equal(running.loopShift, -75);
  assert.equal(petSpriteLayout("failed", 11).loopShift, -100);
  assert.ok(Math.abs(petSpriteLayout("done", 11).rowShift - (-300 / 11)) < 1e-9);
});

test("pupils look toward the point and stop at the edge of the eye", () => {
  assert.deepEqual(gazeOffset(0, 0, 3), { x: 0, y: 0 });
  assert.deepEqual(gazeOffset(500, 0, 3), { x: 3, y: 0 });
  const near = gazeOffset(45, 0, 3, 90);
  assert.equal(near.x, 1.5);
  const down = gazeOffset(0, 500, 3);
  assert.equal(down.x, 0);
  assert.equal(down.y, 2.25);
  const diagonal = gazeOffset(-300, -300, 2);
  assert.ok(diagonal.x < 0 && diagonal.y < 0 && Math.hypot(diagonal.x, diagonal.y) <= 2);
});

test("the size setting is 24 px like the rings, kept within what the bar fits", () => {
  assert.equal(centerPatternSize({}), 24);
  assert.equal(centerPatternSize({ size: 18 }), 18);
  assert.equal(centerPatternSize({ size: 21.6 }), 22);
  assert.equal(centerPatternSize({ size: 4 }), 16);
  assert.equal(centerPatternSize({ size: 99 }), 30);
  assert.equal(centerPatternSize({ size: "28" }), 24);
  assert.equal(centerPatternSize({ size: Number.NaN }), 24);
});

test("plugin settings pick a pattern, falling back to the eyes", () => {
  assert.deepEqual(centerPatternChoice({ pattern: "cat" }), { pattern: "cat", petId: null });
  assert.deepEqual(centerPatternChoice({ pattern: "mark" }), { pattern: "mark", petId: null });
  assert.deepEqual(centerPatternChoice({ pattern: "pet" }), { pattern: "pet", petId: "xiaoba" });
  assert.deepEqual(centerPatternChoice({ pattern: "pet", pet: " noir " }), { pattern: "pet", petId: "noir" });
  assert.deepEqual(centerPatternChoice({ pattern: "pet", pet: "" }), { pattern: "eyes", petId: null });
  assert.deepEqual(centerPatternChoice({ pattern: "dragon" }), { pattern: "eyes", petId: null });
  assert.deepEqual(centerPatternChoice({}), { pattern: "eyes", petId: null });
});

test("v3 config normalizes malformed values and omits defaults when saving", () => {
  assert.deepEqual(centerConfig({}), { pattern: "eyes", pet: "xiaoba", size: 24 });
  assert.deepEqual(centerConfig({ pattern: "dragon", pet: 12, size: "big" }), { pattern: "eyes", pet: "xiaoba", size: 24 });
  assert.deepEqual(centerConfig({ pattern: "pet", pet: " noir ", size: 18 }), { pattern: "pet", pet: "noir", size: 18 });
  assert.equal(storedCenterValue("pattern", "eyes"), null);
  assert.equal(storedCenterValue("pattern", "cat"), "cat");
  assert.equal(storedCenterValue("pet", "xiaoba"), null);
  assert.equal(storedCenterValue("pet", ""), "");
  assert.equal(storedCenterValue("pet", " noir "), "noir");
  assert.equal(storedCenterValue("size", 24), null);
  assert.equal(storedCenterValue("size", 99), 30);
});

test("the centre acts out the agents: waiting > running > compacting > failed > stale > just done > idle, and pets reuse their rows", () => {
  const now = 100_000;
  const at = (phase, ago = 0) => ({ phase, updatedAt: now - ago });
  assert.equal(centerMoodFor([], now), "idle");
  assert.equal(centerMoodFor([at("running"), at("waiting")], now), "waiting");
  assert.equal(centerMoodFor([at("failed"), at("running")], now), "running");
  assert.equal(centerMoodFor([at("stale"), at("failed")], now), "failed");
  assert.equal(centerMoodFor([at("stale"), at("completed", 1000)], now), "stale");
  const squeezing = (phase) => ({ ...at(phase), compacting: true });
  assert.equal(centerMoodFor([squeezing("running")], now), "compacting");
  assert.equal(centerMoodFor([squeezing("completed"), at("failed")], now), "compacting");
  assert.equal(centerMoodFor([squeezing("running"), at("running")], now), "running");
  assert.equal(centerMoodFor([squeezing("running"), at("waiting")], now), "waiting");
  assert.equal(petMoodOf("stale"), "failed");
  assert.equal(petMoodOf("compacting"), "running");
  assert.equal(petMoodOf("waiting"), "waiting");
  assert.equal(centerMoodFor([at("completed", 1000)], now), "done");
  assert.equal(centerMoodFor([at("completed", PET_DONE_HOLD_MS)], now), "idle");
  assert.equal(petMoodChangesAt([at("completed", 1000), at("completed", 2000)], now), now + 1000);
  assert.equal(petMoodChangesAt([at("completed", 5000), at("running")], now), null);
});

test("the pet list keeps 'none chosen' first and says why it is empty", () => {
  const labels = { unset: "unset", none: "none", failed: "failed", loading: "loading", missing: (id) => `${id}?`, app: "app" };
  const pets = [
    { id: "a", displayName: "A", source: "app" },
    { id: "b", displayName: "B", source: "codex" },
  ];
  assert.deepEqual(petChoices(pets, "b", labels).map((c) => c.label), ["unset", "A · app", "B"]);
  assert.deepEqual(petChoices(pets, "", labels)[0], { value: "", label: "unset" });
  assert.deepEqual(petChoices(pets, "gone", labels).at(-1), { value: "gone", label: "gone?" });
  assert.deepEqual(petChoices([], "", labels), [{ value: "", label: "none" }]);
  assert.deepEqual(petChoices("failed", "b", labels), [{ value: "", label: "failed" }, { value: "b", label: "b" }]);
  assert.deepEqual(petChoices("loading", "b", labels), [{ value: "b", label: "loading" }]);
});
