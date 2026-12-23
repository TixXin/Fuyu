import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/system-monitor/src/protocol.ts";
import { Scheduler } from "../../../plugins/v3/official/system-monitor/src/host/scheduler.ts";
import { createMacSource, MAC_COMMANDS } from "../../../plugins/v3/official/system-monitor/src/host/mac/source.ts";
import { PowerShellHelper } from "../../../plugins/v3/official/system-monitor/src/host/win/helper.ts";
import { createWindowsSource } from "../../../plugins/v3/official/system-monitor/src/host/win/source.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/system-monitor", import.meta.url));
const FIXTURES = fileURLToPath(new URL("../../../plugins/v3/official/system-monitor/test/fixtures/", import.meta.url));
const fixture = (name) => readFileSync(FIXTURES + name, "utf8").replace(/\r\n/g, "\n");
const scratch = mkdtempSync(join(tmpdir(), "fuyu-sysmon-idle-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

class Clock {
  now = 1_000_000;
  timers = [];
  nextId = 1;

  after = (callback, ms) => {
    const timer = { id: this.nextId++, at: this.now + ms, callback };
    this.timers.push(timer);
    return () => {
      this.timers = this.timers.filter((item) => item !== timer);
    };
  };

  advance(ms) {
    const until = this.now + ms;
    for (;;) {
      const due = this.timers.filter((timer) => timer.at <= until).sort((a, b) => a.at - b.at)[0];
      if (!due) break;
      this.timers = this.timers.filter((timer) => timer !== due);
      this.now = due.at;
      due.callback();
    }
    this.now = until;
  }
}

class FakeChild {
  killed = false;
  listeners = { error: [], exit: [] };
  stdoutListeners = [];
  lines = [];

  constructor(answer) {
    this.answer = answer;
    this.stdin = {
      write: (chunk) => {
        for (const line of chunk.split("\n").filter(Boolean)) {
          this.lines.push(line);
          const [id, kind, argument] = line.split(" ");
          const reply = this.answer(kind, argument);
          if (reply === undefined) continue;
          queueMicrotask(() => this.emitStdout(`${JSON.stringify({ id: Number(id), ok: true, data: reply })}\r\n`));
        }
        return true;
      },
      end: () => {},
      on: () => this.stdin,
    };
    this.stdout = {
      setEncoding: () => {},
      on: (_event, listener) => {
        this.stdoutListeners.push(listener);
        return this.stdout;
      },
    };
    this.stderr = null;
  }

  emitStdout(text) {
    for (const listener of this.stdoutListeners) listener(text);
  }

  on(event, listener) {
    this.listeners[event].push(listener);
    return this;
  }

  kill() {
    if (this.killed) return true;
    this.killed = true;
    queueMicrotask(() => this.listeners.exit.forEach((listener) => listener(null, "SIGTERM")));
    return true;
  }

  unref() {}
}

const WINDOWS_ANSWERS = {
  net: () => ({ received: 1000, sent: 100 }),
  battery: () => ({ present: false }),
  thermal: () => ({ values: [3132] }),
  procs: () => ({ rows: [[10, "a.exe", 100, 1000]] }),
  gpu: () => ({ pending: true }),
  taskmgr: () => ({ started: true }),
};

const MAC_OUTPUTS = {
  [MAC_COMMANDS.vmStat[0]]: fixture("mac/vm_stat.txt"),
  [MAC_COMMANDS.netstat[0]]: fixture("mac/netstat-ibn.txt"),
  [MAC_COMMANDS.ps[0]]: fixture("mac/ps.txt"),
  [MAC_COMMANDS.pmset[0]]: fixture("mac/pmset-ac.txt"),
  [MAC_COMMANDS.ioreg[0]]: fixture("mac/ioreg-accelerator.txt"),
};

function setup(kind, config = {}, outputs = {}) {
  const clock = new Clock();
  const exec = {
    runs: [],
    children: [],
    answer: (k) => WINDOWS_ANSWERS[k]?.(),
    async run(file, args) {
      exec.runs.push([file, ...args].join(" "));
      if (file in outputs) return outputs[file];
      throw Object.assign(new Error(`${file}: ENOENT`), { missing: true });
    },
    start(file, args) {
      const child = new FakeChild((k, arg) => exec.answer(k, arg));
      child.file = file;
      child.args = args;
      exec.children.push(child);
      return child;
    },
    async launch() {},
  };
  const cores = () => 4;
  const helper = new PowerShellHelper({ exec, now: () => clock.now, after: clock.after });
  const source =
    kind === "windows"
      ? createWindowsSource({ exec, helper, now: () => clock.now, cores })
      : createMacSource(exec, cores, () => 16 * 1024 ** 3);
  const intervals = [];
  const published = [];
  const scheduler = new Scheduler({
    source,
    config: { ...DEFAULT_CONFIG, ...config },
    now: () => clock.now,
    every: (_callback, ms) => {
      const entry = { ms, live: true };
      intervals.push(entry);
      return () => {
        entry.live = false;
      };
    },
    after: clock.after,
    readCpu: () => ({ percent: 12.5, cores: [10, 15], model: "Test CPU" }),
    readMemory: () => ({ totalBytes: 32 * 1024 ** 3, freeBytes: 8 * 1024 ** 3 }),
    info: () => ({ uptimeSec: 60, hostname: "test", arch: "x64" }),
    publish: (sample) => published.push(sample),
  });
  scheduler.sync();
  const live = () => intervals.filter((entry) => entry.live).map((entry) => entry.ms);
  return { clock, exec, helper, scheduler, live, published };
}

test("Windows: starts idle with no windows connected, stops helper after grace period when all windows close, and avoids flapping on brief hide", async () => {
  const { exec, scheduler, helper, live, clock, published } = setup("windows", { barNetwork: true });
  assert.equal(scheduler.sampling, false);
  assert.deepEqual(live(), []);
  assert.equal(exec.children.length, 0);

  scheduler.setConnected(true);
  scheduler.watchBar("bar-1", true);
  assert.equal(scheduler.sampling, true);
  assert.deepEqual(live(), [DEFAULT_CONFIG.intervalMs]);
  await scheduler.tick(true);
  assert.equal(exec.children.length, 1);
  assert.equal(helper.running, true);

  scheduler.watchBar("bar-1", false);
  scheduler.setConnected(false);
  assert.equal(scheduler.sampling, false);
  assert.deepEqual(live(), []);
  clock.advance(5_000);
  assert.equal(helper.running, true);

  scheduler.setConnected(true);
  scheduler.watchBar("bar-1", true);
  assert.equal(scheduler.sampling, true);
  await scheduler.tick(true);
  assert.equal(helper.starts, 1);

  scheduler.watch("page-1", true);
  assert.deepEqual(live(), [1000]);
  await scheduler.tick(true);
  scheduler.setConnected(false);
  assert.equal(scheduler.pageOpen, false);
  assert.equal(scheduler.sampling, false);
  assert.deepEqual(live(), []);
  clock.advance(16_000);
  assert.equal(helper.running, false);
  assert.equal(exec.children[0].killed, true);

  let releaseNet;
  exec.answer = (kind) => (kind === "net" ? undefined : WINDOWS_ANSWERS[kind]?.());
  const originalStart = exec.start.bind(exec);
  exec.start = (file, args) => {
    const child = originalStart(file, args);
    const origWrite = child.stdin.write.bind(child.stdin);
    child.stdin.write = (chunk) => {
      for (const line of chunk.split("\n").filter(Boolean)) {
        const [id, kind] = line.split(" ");
        if (kind === "net") {
          child.lines.push(line);
          releaseNet = () => child.emitStdout(`${JSON.stringify({ id: Number(id), ok: true, data: { received: 2000, sent: 200 } })}\r\n`);
          return true;
        }
      }
      return origWrite(chunk);
    };
    return child;
  };

  published.length = 0;
  scheduler.setConnected(true);
  scheduler.watch("page-2", true);
  const pending = scheduler.tick(true);
  assert.equal(published.length, 1);
  assert.equal(published[0].cpuPercent, 12.5);
  assert.equal(published[0].memoryPercent, 75);
  releaseNet();
  await pending;
  assert.equal(published.length, 2);
});

test("Windows: with background recording, closing the page leaves no gap in the GPU curve", async () => {
  const { clock, scheduler } = setup("windows", { backgroundHistory: true }, { "nvidia-smi": fixture("windows/nvidia-smi.txt") });
  const step = (ms) => {
    clock.advance(ms);
    return scheduler.tick();
  };
  scheduler.watchBar("bar-1", true);
  scheduler.watch("page", true);
  for (let i = 0; i < 6; i += 1) await step(1000);
  scheduler.watch("page", false);
  const before = scheduler.historySnapshot().points.length;
  for (let i = 0; i < 4; i += 1) await step(2000);
  const { points } = scheduler.historySnapshot();
  assert.ok(points.length > before, "recording goes on after the page closes");
  assert.deepEqual([...new Set(points.map((point) => point.gpu))], [37]);
});

test("macOS: runs no commands with every window closed, and stops when the last one disconnects", async () => {
  const { exec, scheduler, live, clock } = setup("macos", {}, MAC_OUTPUTS);
  assert.equal(scheduler.sampling, false);
  assert.deepEqual(live(), []);
  assert.deepEqual(exec.runs, []);

  scheduler.setConnected(true);
  assert.deepEqual(live(), [5000]);

  scheduler.watchBar("bar-1", true);
  assert.equal(scheduler.sampling, true);
  await scheduler.tick(true);
  assert.ok(exec.runs.length > 0);

  const runsBeforeDisconnect = exec.runs.length;
  scheduler.setConnected(false);
  assert.equal(scheduler.sampling, false);
  assert.deepEqual(live(), []);
  clock.advance(20_000);
  assert.equal(exec.runs.length, runsBeforeDisconnect);
});

test("startHost: @fuyu/system-monitor starts idle with 0 timers, samples on watchBar/watchPage, and stops when the last window subscriber disconnects", async () => {
  const packed = await pack(PLUGIN_DIR, {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built"),
    packDir: join(scratch, "packed"),
  });
  assert.deepEqual(packed.manifest.fuyu.nodeApis, ["child_process", "fs", "os", "path"]);
  const hostDir = join(scratch, "host-data");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });

  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", enableWorkerPool: false });
  try {
    await host.settle();
    const sysmon = (method, params) => host.ctx.clients.call("@fuyu/system-monitor", method, params);
    const sysmonTimers = () => host.timers()["@fuyu/system-monitor"] ?? 0;

    assert.equal(sysmonTimers(), 0);
    const initial = await sysmon("getState", { locale: "zh-CN" });
    assert.equal(initial.sampling, false);
    assert.ok(initial.sample && initial.sample.memoryTotalBytes > 0);
    assert.equal(sysmonTimers(), 0);

    host.serviceHub.windowCall("service.on", { service: "fuyu.system-monitor/v1", event: "connected" }, "island", "@fuyu/system-monitor");
    const barOn = await sysmon("watchBar", { viewerId: "bar-1", active: true });
    assert.equal(barOn.sampling, true);
    assert.equal(sysmonTimers(), 1);

    const watching = await sysmon("watchPage", { viewerId: "page-1", active: true });
    assert.equal(watching.sampling, true);

    host.serviceHub.dropSubscriber("island\0@fuyu/system-monitor");
    const afterDisconnect = await sysmon("getState", { locale: "zh-CN" });
    assert.equal(afterDisconnect.sampling, false);
  } finally {
    await host.stop();
  }
});
