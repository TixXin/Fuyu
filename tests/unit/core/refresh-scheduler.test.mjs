import assert from "node:assert/strict";
import test from "node:test";
import { CALENDAR_REFRESH_SPEC } from "../../../src/desktop/ui/features/calendar/storage.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import {
  AGENT_SESSIONS_BUSY_INTERVAL_MS,
  AGENT_SESSIONS_IDLE_INTERVAL_MS,
  AGENT_SESSIONS_REFRESH_SPEC,
  AGENT_SESSIONS_SAVER_BUSY_INTERVAL_MS,
  resolveEffectivePowerMode,
  resolveTaskInterval,
  shouldRefreshOnWake,
} from "../../../src/desktop/ui/lib/refresh-scheduler/policy.ts";
import { createRefreshScheduler } from "../../../src/desktop/ui/lib/refresh-scheduler/scheduler.ts";

function createFakeClock(start = 1_000_000) {
  let now = start;
  let nextId = 1;
  const intervals = new Map();
  return {
    clock: {
      now: () => now,
      setInterval: (callback, ms) => {
        const id = nextId++;
        intervals.set(id, { callback, ms, nextAt: now + ms });
        return id;
      },
      clearInterval: (id) => {
        intervals.delete(id);
      },
    },
    advance(ms) {
      const target = now + ms;
      while (true) {
        let earliest = null;
        for (const [id, entry] of intervals) {
          if (entry.nextAt <= target && (!earliest || entry.nextAt < earliest.entry.nextAt)) {
            earliest = { id, entry };
          }
        }
        if (!earliest) break;
        now = earliest.entry.nextAt;
        earliest.entry.nextAt += earliest.entry.ms;
        earliest.entry.callback();
      }
      now = target;
    },
    activeIntervals() {
      return [...intervals.values()].map((entry) => entry.ms);
    },
  };
}

test("powerMode defaults to smart and preserves valid choices without losing user value on low power", () => {
  assert.equal(normalizeSettings(undefined).powerMode, "smart");
  assert.equal(normalizeSettings({ powerMode: "normal" }).powerMode, "normal");
  assert.equal(normalizeSettings({ powerMode: "saver" }).powerMode, "saver");
  assert.equal(normalizeSettings({ powerMode: "invalid" }).powerMode, "smart");

  assert.equal(resolveEffectivePowerMode("normal", false), "normal");
  assert.equal(resolveEffectivePowerMode("smart", false), "smart");
  assert.equal(resolveEffectivePowerMode("normal", true), "saver");
  assert.equal(resolveEffectivePowerMode("smart", true), "saver");
  assert.equal(resolveEffectivePowerMode("saver", true), "saver");
});

test("resolveTaskInterval applies mode and island state while keeping critical tasks unthrottled", () => {
  const background = {
    id: "peripheral-battery",
    normalMs: 60_000,
    smartCollapsedMs: 180_000,
    saverActiveMs: 120_000,
    saverCollapsedMs: 300_000,
  };
  assert.equal(resolveTaskInterval(background, { userMode: "normal", systemLowPower: false, active: false, hidden: false }), 60_000);
  assert.equal(resolveTaskInterval(background, { userMode: "smart", systemLowPower: false, active: true, hidden: false }), 60_000);
  assert.equal(resolveTaskInterval(background, { userMode: "smart", systemLowPower: false, active: false, hidden: false }), 180_000);
  assert.equal(resolveTaskInterval(background, { userMode: "saver", systemLowPower: false, active: true, hidden: false }), 120_000);
  assert.equal(resolveTaskInterval(background, { userMode: "saver", systemLowPower: false, active: false, hidden: false }), 300_000);
  assert.equal(resolveTaskInterval(background, { userMode: "normal", systemLowPower: true, active: false, hidden: false }), 300_000);
  assert.equal(resolveTaskInterval(background, { userMode: "normal", systemLowPower: false, active: true, hidden: true }), null);

  const critical = { id: "alarm", normalMs: 1_000, critical: true };
  assert.equal(resolveTaskInterval(critical, { userMode: "smart", systemLowPower: false, active: false, hidden: true }), 1_000);
  assert.equal(resolveTaskInterval(critical, { userMode: "saver", systemLowPower: true, active: false, hidden: false }), 1_000);
  assert.equal(resolveTaskInterval(critical, { userMode: "saver", systemLowPower: true, active: false, hidden: true }), 1_000);
});

test("scheduler keeps critical tasks running even when document is hidden in smart or saver mode", () => {
  const fake = createFakeClock(20_000);
  const scheduler = createRefreshScheduler(fake.clock);
  let alarmRuns = 0;

  scheduler.setUserPowerMode("smart");
  scheduler.setIslandActivity(false);
  scheduler.setDocumentHidden(true);
  const stop = scheduler.register(
    { id: "alarm", normalMs: 1_000, critical: true },
    () => {
      alarmRuns += 1;
    },
  );

  assert.deepEqual(fake.activeIntervals(), [1_000]);
  fake.advance(3_000);
  assert.equal(alarmRuns, 3);

  scheduler.setSystemLowPower(true);
  assert.deepEqual(fake.activeIntervals(), [1_000]);
  fake.advance(2_000);
  assert.equal(alarmRuns, 5);

  stop();
  assert.deepEqual(fake.activeIntervals(), []);
});

test("scheduler slows down while collapsed, refreshes immediately on wake when stale, and restores saved mode after low power", () => {
  const fake = createFakeClock(10_000);
  const scheduler = createRefreshScheduler(fake.clock);
  let runs = 0;

  scheduler.setUserPowerMode("smart");
  scheduler.setIslandActivity(false);
  const stop = scheduler.register(
    {
      id: "battery",
      normalMs: 60_000,
      smartCollapsedMs: 180_000,
      saverActiveMs: 120_000,
      saverCollapsedMs: null,
    },
    () => {
      runs += 1;
    },
    { runImmediately: true },
  );

  assert.equal(runs, 1);
  assert.deepEqual(fake.activeIntervals(), [180_000]);

  fake.advance(65_000);
  assert.equal(runs, 1);

  scheduler.setIslandActivity(true);
  assert.equal(runs, 2);
  assert.deepEqual(fake.activeIntervals(), [60_000]);

  fake.advance(10_000);
  scheduler.setIslandActivity(false);
  assert.deepEqual(fake.activeIntervals(), [180_000]);

  scheduler.setIslandActivity(true);
  assert.equal(runs, 2);

  scheduler.setIslandActivity(false);
  scheduler.setSystemLowPower(true);
  assert.equal(scheduler.getPowerSnapshot().userMode, "smart");
  assert.equal(scheduler.getPowerSnapshot().effectiveMode, "saver");
  assert.deepEqual(fake.activeIntervals(), []);

  fake.advance(120_000);
  assert.equal(runs, 2);

  scheduler.setSystemLowPower(false);
  assert.equal(scheduler.getPowerSnapshot().userMode, "smart");
  assert.equal(scheduler.getPowerSnapshot().effectiveMode, "smart");
  assert.deepEqual(fake.activeIntervals(), [180_000]);

  stop();
  assert.deepEqual(fake.activeIntervals(), []);
});

test("shouldRefreshOnWake respects refreshOnWake false and non-accelerating transitions", () => {
  const spec = { id: "sample", normalMs: 10_000, refreshOnWake: false };
  assert.equal(shouldRefreshOnWake(spec, 30_000, 10_000, 0, 50_000), false);
  const normal = { id: "sample", normalMs: 10_000 };
  assert.equal(shouldRefreshOnWake(normal, 10_000, 30_000, 0, 50_000), false);
  assert.equal(shouldRefreshOnWake(normal, 30_000, 10_000, 45_000, 50_000), false);
  assert.equal(shouldRefreshOnWake(normal, 30_000, 10_000, 39_000, 50_000), true);
});

test("calendar background refresh slows down when collapsed and catches up on wake unless already marked fresh", () => {
  assert.equal(
    resolveTaskInterval(CALENDAR_REFRESH_SPEC, { userMode: "normal", systemLowPower: false, active: false, hidden: false }),
    60_000,
  );
  assert.equal(
    resolveTaskInterval(CALENDAR_REFRESH_SPEC, { userMode: "smart", systemLowPower: false, active: true, hidden: false }),
    60_000,
  );
  assert.equal(
    resolveTaskInterval(CALENDAR_REFRESH_SPEC, { userMode: "smart", systemLowPower: false, active: false, hidden: false }),
    180_000,
  );
  assert.equal(
    resolveTaskInterval(CALENDAR_REFRESH_SPEC, { userMode: "saver", systemLowPower: false, active: true, hidden: false }),
    120_000,
  );
  assert.equal(
    resolveTaskInterval(CALENDAR_REFRESH_SPEC, { userMode: "saver", systemLowPower: false, active: false, hidden: false }),
    300_000,
  );

  const fake = createFakeClock(100_000);
  const scheduler = createRefreshScheduler(fake.clock);
  let runs = 0;

  scheduler.setUserPowerMode("smart");
  scheduler.setIslandActivity(false);
  const stop = scheduler.register(
    CALENDAR_REFRESH_SPEC,
    () => {
      runs += 1;
    },
    { runImmediately: true },
  );
  assert.equal(runs, 1);
  assert.deepEqual(fake.activeIntervals(), [180_000]);

  fake.advance(90_000);
  assert.equal(runs, 1);

  scheduler.setIslandActivity(true);
  assert.equal(runs, 2);
  assert.deepEqual(fake.activeIntervals(), [60_000]);

  scheduler.setIslandActivity(false);
  fake.advance(80_000);
  scheduler.markRan(CALENDAR_REFRESH_SPEC.id);
  fake.advance(10_000);
  scheduler.setIslandActivity(true);
  assert.equal(runs, 2);

  stop();
  assert.deepEqual(fake.activeIntervals(), []);
});

test("agent sessions polling only slows to 3s when saver mode is effective and inactive", () => {
  assert.equal(AGENT_SESSIONS_BUSY_INTERVAL_MS, 1_000);
  assert.equal(AGENT_SESSIONS_SAVER_BUSY_INTERVAL_MS, 3_000);
  assert.equal(AGENT_SESSIONS_IDLE_INTERVAL_MS, 3_000);

  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "normal", systemLowPower: false, active: true, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "normal", systemLowPower: false, active: false, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "smart", systemLowPower: false, active: true, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "smart", systemLowPower: false, active: false, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "saver", systemLowPower: false, active: true, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "saver", systemLowPower: false, active: false, hidden: false }),
    3_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "normal", systemLowPower: true, active: false, hidden: false }),
    3_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "smart", systemLowPower: true, active: true, hidden: false }),
    1_000,
  );
  assert.equal(
    resolveTaskInterval(AGENT_SESSIONS_REFRESH_SPEC, { userMode: "saver", systemLowPower: false, active: true, hidden: true }),
    null,
  );
});

test("agent sessions scheduler runs every 3s while collapsed in saver mode and wakes back to 1s immediately on expand", () => {
  const fake = createFakeClock(50_000);
  const scheduler = createRefreshScheduler(fake.clock);
  let runs = 0;

  scheduler.setUserPowerMode("saver");
  scheduler.setIslandActivity(false);
  const stop = scheduler.register(
    AGENT_SESSIONS_REFRESH_SPEC,
    () => {
      runs += 1;
    },
    { runImmediately: true },
  );

  assert.equal(runs, 1);
  assert.deepEqual(fake.activeIntervals(), [3_000]);

  fake.advance(2_999);
  assert.equal(runs, 1);

  fake.advance(1);
  assert.equal(runs, 2);

  fake.advance(1_200);
  scheduler.setIslandActivity(true);
  assert.equal(runs, 3);
  assert.deepEqual(fake.activeIntervals(), [1_000]);

  fake.advance(2_000);
  assert.equal(runs, 5);

  scheduler.setIslandActivity(false);
  assert.deepEqual(fake.activeIntervals(), [3_000]);

  fake.advance(1_500);
  scheduler.markRan(AGENT_SESSIONS_REFRESH_SPEC.id);
  fake.advance(400);
  scheduler.setIslandActivity(true);
  assert.equal(runs, 5);
  assert.deepEqual(fake.activeIntervals(), [1_000]);

  scheduler.setIslandActivity(false);
  scheduler.setUserPowerMode("smart");
  assert.deepEqual(fake.activeIntervals(), [1_000]);

  scheduler.setSystemLowPower(true);
  assert.deepEqual(fake.activeIntervals(), [3_000]);

  scheduler.setSystemLowPower(false);
  assert.deepEqual(fake.activeIntervals(), [1_000]);

  stop();
  assert.deepEqual(fake.activeIntervals(), []);
});
