import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/system-monitor/src/protocol.ts";
import { Scheduler } from "../../../plugins/v3/official/system-monitor/src/host/scheduler.ts";
import { createMacSource, MAC_COMMANDS } from "../../../plugins/v3/official/system-monitor/src/host/mac/source.ts";

const FIXTURES = fileURLToPath(new URL("../../../plugins/v3/official/system-monitor/test/fixtures/", import.meta.url));
const fixture = (name) => readFileSync(FIXTURES + name, "utf8").replace(/\r\n/g, "\n");
const GB = 1e9;
const ON_BATTERY = { network: { down: 2048.4, up: 512 }, battery: { level: 72, pluggedIn: false, charging: false } };
const NAMES = Object.fromEntries(Object.entries(MAC_COMMANDS).map(([name, [file]]) => [file, name]));

function setup(config, { readStats = async () => ON_BATTERY } = {}) {
  let now = 1_000_000;
  const disk = { plain: 50 * GB, purgeable: 40 * GB };
  const runs = [];
  const outputs = {
    vmStat: () => fixture("mac/vm_stat.txt"),
    netstat: () => fixture("mac/netstat-ibn.txt"),
    pmset: () => fixture("mac/pmset-charging.txt"),
    ioreg: () => fixture("mac/ioreg-accelerator.txt"),
    ps: () => fixture("mac/ps.txt"),
    diskSpace: () => JSON.stringify({ total: 500 * GB, free: disk.plain + disk.purgeable }),
  };
  const exec = {
    async run(file) {
      runs.push(NAMES[file]);
      return outputs[NAMES[file]]();
    },
  };
  const source = createMacSource(exec, () => 4, () => 16 * 1024 ** 3, {
    now: () => now,
    readStats,
    freeSpace: async () => disk.plain,
  });
  const scheduler = new Scheduler({
    source,
    config: { ...DEFAULT_CONFIG, ...config },
    now: () => now,
    every: () => () => {},
    after: () => () => {},
    readCpu: () => ({ percent: 10, cores: [10], model: "Test CPU" }),
    readMemory: () => ({ totalBytes: 32 * 1024 ** 3, freeBytes: 1024 }),
    info: () => ({ uptimeSec: 1, hostname: "test", arch: "arm64" }),
    publish: () => {},
  });
  const run = async (seconds, every) => {
    for (let at = 0; at < seconds; at += every) {
      now += every * 1000;
      await scheduler.tick();
    }
    return scheduler.sample;
  };
  const count = () => runs.splice(0).reduce((all, name) => ({ ...all, [name]: (all[name] ?? 0) + 1 }), {});
  return { scheduler, run, count, disk };
}

const HIDDEN_BAR = { showOnBar: false };
const ONLY = { barCpu: false, barMemory: false };

test("macOS: a minute with the page closed and no bar only starts ioreg four times and keeps every curve", async () => {
  const { scheduler, run, count } = setup(HIDDEN_BAR);
  scheduler.setConnected(true);
  const first = await run(5, 5);
  count();
  const last = await run(60, 5);
  assert.deepEqual(count(), { ioreg: 4 });
  assert.equal(last.memoryUsedBytes, first.memoryUsedBytes, "the last memory reading stays");
  const points = scheduler.historySnapshot().points.slice(1);
  assert.ok(points.every((point) => point.down === 2048 && point.up === 512 && point.gpu === 51));
});

test("macOS: a bar nobody can see costs no more than no bar and leaves no gap in the curves", async () => {
  const { scheduler, run, count } = setup({ intervalMs: 2000 });
  scheduler.setInterest(["connected", "bar"]);
  scheduler.watchBar("bar-1", true);
  await run(60, 2);
  assert.equal(count().vmStat, 30);
  scheduler.watchBar("bar-1", false);
  await run(60, 5);
  assert.deepEqual(count(), { ioreg: 4 });
  const points = scheduler.historySnapshot().points.slice(1);
  assert.ok(points.every((point) => point.down === 2048 && point.gpu === 51));
  assert.ok(points.slice(1).every((point, index) => point.at - points[index].at < 10_000), "at most one reading late when the bar goes away");
});

test("macOS: an island window that is gone stops counting as a visible bar or page while another window stays", async () => {
  const { scheduler, run, count } = setup({ intervalMs: 2000 });
  scheduler.setInterest(["connected", "bar"]);
  scheduler.watchBar("island-bar", true);
  await run(4, 2);
  count();
  scheduler.setInterest(["connected"]);
  assert.equal(scheduler.barWatching, false);
  await run(60, 5);
  assert.deepEqual(count(), { ioreg: 4 });

  scheduler.setInterest(["connected", "page"]);
  scheduler.watch("island-page", true);
  scheduler.setInterest(["connected"]);
  assert.equal(scheduler.pageOpen, false);
  scheduler.setInterest([]);
  assert.equal(scheduler.sampling, false);
});

test("a window that never says it is watching keeps working as before", () => {
  const { scheduler } = setup({});
  scheduler.watchBar("bar-1", true);
  scheduler.setInterest(["connected"]);
  assert.equal(scheduler.barWatching, true);
});

test("macOS: memory on the bar is still read at the bar interval", async () => {
  const { scheduler, run, count } = setup({ intervalMs: 2000 });
  scheduler.setConnected(true);
  scheduler.watchBar("bar-1", true);
  await run(60, 2);
  assert.equal(count().vmStat, 30);
});

test("macOS: network speed and battery come from Fuyu on the page and on the bar", async () => {
  const { scheduler, run, count } = setup({ ...ONLY, barNetwork: true, barBattery: true });
  scheduler.watchBar("bar-1", true);
  await run(4, 2);
  scheduler.watch("page", true);
  const sample = await run(12, 1);
  assert.deepEqual(sample.network, { status: "ok", value: { downBytesPerSec: 2048, upBytesPerSec: 512 } });
  assert.deepEqual(sample.battery, { status: "ok", value: { percent: 72, charging: false, pluggedIn: false } });
  const runs = count();
  assert.deepEqual([runs.netstat, runs.pmset], [undefined, undefined]);
});

test("macOS: a Fuyu without the service still reads both with netstat and pmset", async () => {
  const { scheduler, run, count } = setup({ ...ONLY, barNetwork: true, barBattery: true }, {
    readStats: async () => {
      throw Object.assign(new Error("no provider"), { code: "not-ready" });
    },
  });
  scheduler.watchBar("bar-1", true);
  const sample = await run(4, 2);
  assert.deepEqual(sample.network, { status: "ok", value: { downBytesPerSec: 0, upBytesPerSec: 0 } });
  assert.deepEqual(sample.battery, { status: "ok", value: { percent: 64, charging: true, pluggedIn: true } });
  const runs = count();
  assert.deepEqual([runs.netstat, runs.pmset], [2, 1]);
});

test("macOS: disk free space follows every read but osascript runs only every 5 minutes or after a big change", async () => {
  const { scheduler, run, count, disk } = setup({ ...ONLY, barDisk: true });
  scheduler.watchBar("bar-1", true);
  const free = async (seconds) => (await run(seconds, 10)).disk.value.freeBytes;
  assert.equal(await free(10), 90 * GB);
  assert.equal(count().diskSpace, 1);

  disk.plain -= 0.5 * GB;
  assert.equal(await free(30), 89.5 * GB, "a small change shows without osascript");
  assert.equal(count().diskSpace, undefined);

  disk.plain += 30 * GB;
  disk.purgeable -= 30 * GB;
  assert.equal(await free(30), 89.5 * GB, "purged space is not counted twice");
  assert.equal(count().diskSpace, 1);

  await run(290, 10);
  assert.equal(count().diskSpace, undefined);
  await run(30, 10);
  assert.equal(count().diskSpace, 1);
});
