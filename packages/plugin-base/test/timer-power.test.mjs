import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import test from "node:test";
import { startHost } from "../src/host/index.mjs";
import { resolvePluginInterval, UNTHROTTLED_PLUGINS } from "../src/host/timer.mjs";
import { FakeClock } from "../src/testing/clock.mjs";

test("resolvePluginInterval throttles background plugins while keeping critical plugins untouched", () => {
  assert.equal(resolvePluginInterval("@fuyu/weather", 1_800_000, { mode: "normal", active: false }), 1_800_000);
  assert.equal(resolvePluginInterval("@fuyu/weather", 1_800_000, { mode: "smart", active: true }), 1_800_000);
  assert.equal(resolvePluginInterval("@fuyu/weather", 1_800_000, { mode: "smart", active: false }), 5_400_000);
  assert.equal(resolvePluginInterval("@fuyu/weather", 1_800_000, { mode: "saver", active: true }), 3_600_000);
  assert.equal(resolvePluginInterval("@fuyu/weather", 1_800_000, { mode: "saver", active: false }), null);

  for (const id of ["agent-status", "messages", "timer", "todos", "@fuyu/alarm", "@fuyu/pomodoro", "@fuyu/countdown", "@fuyu/todo-digest"]) {
    assert.ok(UNTHROTTLED_PLUGINS.has(id), `${id} should be unthrottled`);
    assert.equal(resolvePluginInterval(id, 1_000, { mode: "smart", active: false }), 1_000);
    assert.equal(resolvePluginInterval(id, 1_000, { mode: "saver", active: false }), 1_000);
  }
});

test("host setPowerPolicy slows weather interval while collapsed, refreshes on wake, and never throttles alarm", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-timer-power-"));
  try {
    writeFileSync(
      join(dir, "weather.mjs"),
      `export let runs = 0;
export function apply(ctx) {
  ctx.setInterval(() => {
    runs += 1;
  }, 60_000);
}
`,
    );
    writeFileSync(
      join(dir, "alarm.mjs"),
      `export let runs = 0;
export function apply(ctx) {
  ctx.setInterval(() => {
    runs += 1;
  }, 10_000);
}
`,
    );
    writeFileSync(
      join(dir, "plugins.yml"),
      `- id: "@fuyu/weather"\n  name: ./weather.mjs\n- id: "@fuyu/alarm"\n  name: ./alarm.mjs\n`,
    );

    const clock = new FakeClock(10_000);
    const host = await startHost({ dir, clock });
    await host.settle();
    const weather = await import(pathToFileURL(join(dir, "weather.mjs")).href);
    const alarm = await import(pathToFileURL(join(dir, "alarm.mjs")).href);

    host.setPowerPolicy({ mode: "smart", active: false });
    await clock.advance(60_000);
    assert.equal(weather.runs, 0);
    assert.equal(alarm.runs, 6);

    host.setPowerPolicy({ mode: "smart", active: true });
    assert.equal(weather.runs, 1);

    await clock.advance(60_000);
    assert.equal(weather.runs, 2);
    assert.equal(alarm.runs, 12);

    host.setPowerPolicy({ mode: "saver", active: false });
    await clock.advance(200_000);
    assert.equal(weather.runs, 2);
    assert.equal(alarm.runs, 32);

    host.setPowerPolicy({ mode: "saver", active: true });
    assert.equal(weather.runs, 3);

    await host.stop();
    assert.deepEqual(host.timers(), {});
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
