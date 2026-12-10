import assert from "node:assert/strict";
import test from "node:test";
import {
  createStartupTraceBuffer,
  measureAsyncStage,
  recordMilestone,
  shouldDeferSettingsFileSync,
} from "../../../src/desktop/ui/lib/startupTrace.ts";

test("settings.json sync defers only on main island when localStorage already has settings", () => {
  assert.equal(shouldDeferSettingsFileSync(null, true), true);
  assert.equal(shouldDeferSettingsFileSync(null, false), false);
  assert.equal(shouldDeferSettingsFileSync("settings", true), false);
  assert.equal(shouldDeferSettingsFileSync("screenshot", true), false);
});

test("startup trace buffer records milestones and measures async stages including errors", async () => {
  const buffer = createStartupTraceBuffer(null);
  assert.equal(buffer.window, "main");
  recordMilestone(buffer, "script_start", 1000);
  recordMilestone(buffer, "first_frame", 1200, "double-raf");
  assert.deepEqual(buffer.milestones, [
    { name: "script_start", epochMs: 1000 },
    { name: "first_frame", epochMs: 1200, detail: "double-raf" },
  ]);

  const value = await measureAsyncStage(buffer, "load_window", async () => "ok");
  assert.equal(value, "ok");
  assert.equal(buffer.spans.length, 1);
  assert.equal(buffer.spans[0].name, "load_window");
  assert.ok(buffer.spans[0].durationMs >= 0);
  assert.equal(buffer.spans[0].detail, undefined);

  await assert.rejects(
    () => measureAsyncStage(buffer, "broken_stage", async () => { throw new Error("boom"); }),
    /boom/,
  );
  assert.equal(buffer.spans.length, 2);
  assert.equal(buffer.spans[1].name, "broken_stage");
  assert.equal(buffer.spans[1].detail, "error");
});
