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

test("ctx.setTimeout and ctx.setInterval unref timer handles while ctx.sleep keeps its handle referenced", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-timer-unref-"));
  try {
    writeFileSync(
      join(dir, "sample.mjs"),
      `export let stopTimeout = null;
export let sleepPromise = null;
export function apply(ctx) {
  stopTimeout = ctx.setTimeout(() => {}, 60_000);
  ctx.setInterval(() => {}, 30_000);
  sleepPromise = ctx.sleep(5_000);
}
`,
    );
    writeFileSync(join(dir, "plugins.yml"), `- id: "@fuyu/sample"\n  name: ./sample.mjs\n`);

    const base = new FakeClock(1_000);
    const handles = [];
    const wrap = (timer, kind) => {
      const handle = {
        timer,
        kind,
        delay: timer.delay,
        unreffed: false,
        unrefCalls: 0,
        refCalls: 0,
        unref() {
          this.unreffed = true;
          this.unrefCalls += 1;
          return this;
        },
        ref() {
          this.unreffed = false;
          this.refCalls += 1;
          return this;
        },
      };
      handles.push(handle);
      return handle;
    };
    const clock = {
      now: () => base.now(),
      setTimeout: (fn, ms, ...args) => wrap(base.setTimeout(fn, ms, ...args), "timeout"),
      setInterval: (fn, ms, ...args) => wrap(base.setInterval(fn, ms, ...args), "interval"),
      clearTimeout: (handle) => base.clearTimeout(handle?.timer ?? handle),
      clearInterval: (handle) => base.clearInterval(handle?.timer ?? handle),
    };

    const host = await startHost({ dir, clock });
    await host.settle();
    const mod = await import(pathToFileURL(join(dir, "sample.mjs")).href);

    const longTimeout = handles.find((item) => item.kind === "timeout" && item.delay === 60_000);
    const interval = handles.find((item) => item.kind === "interval" && item.delay === 30_000);
    const sleepTimeout = handles.find((item) => item.kind === "timeout" && item.delay === 5_000);

    assert.ok(longTimeout);
    assert.ok(interval);
    assert.ok(sleepTimeout);
    assert.equal(longTimeout.unreffed, true);
    assert.equal(interval.unreffed, true);
    assert.equal(typeof mod.stopTimeout?.unref, "function");
    assert.equal(sleepTimeout.unreffed, false);

    await base.advance(5_000);
    await mod.sleepPromise;
    await host.stop();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
