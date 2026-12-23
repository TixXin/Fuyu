import assert from "node:assert/strict";
import { test } from "node:test";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/system-monitor/src/protocol.ts";
import { Scheduler } from "../../../plugins/v3/official/system-monitor/src/host/scheduler.ts";
import { createWindowsSource } from "../../../plugins/v3/official/system-monitor/src/host/win/source.ts";

const BAR = { barCpu: false, barMemory: false, barNetwork: true, barBattery: true };
const LAPTOP = {
  network: { down: 2048.4, up: 512 },
  battery: { level: 72, pluggedIn: true, charging: true },
};

function setup(readStats, config = BAR) {
  let now = 1_000_000;
  let timers = [];
  const asked = [];
  const helper = {
    request: async (kind) => {
      asked.push(kind);
      return kind === "battery" ? { present: true, percent: 40, status: 1 } : { received: now, sent: 0 };
    },
    stop() {},
    dispose() {},
  };
  const exec = {
    async run(file) {
      throw Object.assign(new Error(`${file}: ENOENT`), { missing: true });
    },
  };
  const scheduler = new Scheduler({
    source: createWindowsSource({ exec, helper, now: () => now, cores: () => 4, readStats }),
    config: { ...DEFAULT_CONFIG, ...config },
    now: () => now,
    every: () => () => {},
    after: (callback, ms) => {
      const timer = { at: now + ms, callback };
      timers.push(timer);
      return () => {
        timers = timers.filter((item) => item !== timer);
      };
    },
    readCpu: () => ({ percent: 10, cores: [10], model: "Test CPU" }),
    readMemory: () => ({ totalBytes: 1024, freeBytes: 512 }),
    info: () => ({ uptimeSec: 1, hostname: "test", arch: "x64" }),
    publish: () => {},
  });
  const step = async (ms) => {
    now += ms;
    return scheduler.tick();
  };
  const pass = async (ms) => {
    now += ms;
    const due = timers.filter((timer) => timer.at <= now);
    timers = timers.filter((timer) => timer.at > now);
    for (const timer of due) timer.callback();
    await new Promise((resolve) => setImmediate(resolve));
    return scheduler.sample;
  };
  return { asked, scheduler, step, pass };
}

test("Windows: network speed and battery on the bar come from Fuyu and never start PowerShell", async () => {
  const { asked, scheduler, step } = setup(async () => LAPTOP);
  scheduler.watchBar("bar-1", true);
  const first = await step(2000);
  assert.equal(first.network.status, "pending", "the first rate covers the time before the bar was shown");
  assert.deepEqual(first.battery, { status: "ok", value: { percent: 72, charging: true, pluggedIn: true } });
  const second = await step(2000);
  assert.deepEqual(second.network, { status: "ok", value: { downBytesPerSec: 2048, upBytesPerSec: 512 } });
  assert.deepEqual(asked, []);
});

test("Windows: the network cell stays while the bar is out of sight and is fresh again soon after it returns", async () => {
  let stats = LAPTOP;
  const { scheduler, step, pass } = setup(async () => stats);
  scheduler.setConnected(true);
  scheduler.watchBar("bar-1", true);
  await step(2000);
  const shown = (await step(2000)).network;
  assert.equal(shown.value.downBytesPerSec, 2048);

  scheduler.watchBar("bar-1", false);
  assert.deepEqual((await step(5000)).network, shown, "the bar keeps its width while nobody sees it");
  assert.equal(scheduler.historySnapshot().points.at(-1).down, null, "an old speed is not recorded as a new one");

  stats = { ...LAPTOP, network: { down: 9000, up: 900 } };
  await pass(60_000);
  scheduler.watchBar("bar-1", true);
  assert.deepEqual((await scheduler.tick(true)).network, shown);
  scheduler.watchBar("bar-1", false);
  scheduler.watchBar("bar-1", true);
  assert.deepEqual((await scheduler.tick(true)).network, shown, "hidden again before the new speed was in");
  assert.deepEqual((await pass(600)).network, { status: "ok", value: { downBytesPerSec: 9000, upBytesPerSec: 900 } });
});

test("Windows: the network cell is there when the island goes from the page to another one and then collapses", async () => {
  const { scheduler, step, pass } = setup(async () => LAPTOP);
  scheduler.setConnected(true);
  scheduler.watch("page", true);
  await step(1000);
  assert.equal((await step(1000)).network.status, "ok");
  scheduler.watch("page", false);
  scheduler.watchBar("bar-1", true);
  assert.equal((await scheduler.tick(true)).network.status, "ok");
  assert.equal((await pass(600)).network.status, "ok");
});

test("Windows: an old network speed is not shown on the page, or after every window was closed", async () => {
  const { scheduler, step } = setup(async () => LAPTOP);
  const watched = async () => {
    scheduler.setConnected(true);
    scheduler.watchBar("bar-1", true);
    await step(2000);
    await step(2000);
    scheduler.watchBar("bar-1", false);
  };
  await watched();
  scheduler.watch("page", true);
  assert.equal((await scheduler.tick(true)).network.status, "pending");
  scheduler.watch("page", false);

  await watched();
  scheduler.setConnected(false);
  scheduler.setConnected(true);
  scheduler.watchBar("bar-1", true);
  assert.equal((await scheduler.tick(true)).network.status, "pending");
});

test("Windows: background recording keeps the network curve without PowerShell", async () => {
  const { asked, scheduler, step } = setup(async () => LAPTOP, { showOnBar: false, backgroundHistory: true });
  for (let i = 0; i < 3; i += 1) await step(5000);
  assert.deepEqual(scheduler.historySnapshot().points.map((point) => point.down), [null, 2048, 2048]);
  assert.deepEqual(asked, []);
});

test("Windows: a desktop has no battery cell, and a failed read is an error instead of a PowerShell start", async () => {
  const desktop = setup(async () => ({ network: null, battery: null }));
  desktop.scheduler.watchBar("bar-1", true);
  assert.equal((await desktop.step(2000)).battery.status, "absent");

  const broken = setup(async () => {
    throw Object.assign(new Error("no answer"), { code: "timeout" });
  });
  broken.scheduler.watchBar("bar-1", true);
  const sample = await broken.step(2000);
  assert.deepEqual([sample.network.status, sample.battery.status], ["error", "error"]);
  assert.deepEqual([...desktop.asked, ...broken.asked], []);
});

test("Windows: a Fuyu without the service still reads both through the helper", async () => {
  const { asked, scheduler, step } = setup(async () => {
    throw Object.assign(new Error("no provider"), { code: "not-ready" });
  });
  scheduler.watchBar("bar-1", true);
  await step(2000);
  const sample = await step(2000);
  assert.deepEqual(sample.network, { status: "ok", value: { downBytesPerSec: 1000, upBytesPerSec: 0 } });
  assert.deepEqual(sample.battery, { status: "ok", value: { percent: 40, charging: false, pluggedIn: false } });
  assert.deepEqual([...new Set(asked)].sort(), ["battery", "net"]);
});
