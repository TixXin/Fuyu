import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/system-monitor/src/protocol.ts";
import { Scheduler } from "../../../plugins/v3/official/system-monitor/src/host/scheduler.ts";
import { createMacSource, MAC_COMMANDS } from "../../../plugins/v3/official/system-monitor/src/host/mac/source.ts";
import { PowerShellHelper } from "../../../plugins/v3/official/system-monitor/src/host/win/helper.ts";
import { createWindowsSource } from "../../../plugins/v3/official/system-monitor/src/host/win/source.ts";

const FIXTURES = fileURLToPath(new URL("../../../plugins/v3/official/system-monitor/test/fixtures/", import.meta.url));
const fixture = (name) => readFileSync(FIXTURES + name, "utf8").replace(/\r\n/g, "\n");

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

function setup(kind, config = {}, options = {}) {
  const clock = new Clock();
  const outputs = options.outputs ?? {};
  const statfsCalls = [];
  const exec = {
    runs: [],
    children: [],
    answer: options.answer ?? ((k) => (k === "battery" ? { present: true, percent: 72, status: 1 } : { received: 0, sent: 0 })),
    async run(file, args) {
      exec.runs.push([file, ...args].join(" "));
      if (file in outputs) {
        const out = outputs[file];
        if (out instanceof Error) throw out;
        return out;
      }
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
  const helper = new PowerShellHelper({ exec, now: () => clock.now, after: clock.after });
  const source =
    kind === "windows"
      ? createWindowsSource({
          exec,
          helper,
          now: () => clock.now,
          cores: () => 4,
          systemDrive: () => options.drive ?? "C:",
          statfs: async (path) => {
            statfsCalls.push(path);
            return options.statfs ?? { bsize: 4096, blocks: 100_000_000, bavail: 25_000_000 };
          },
        })
      : createMacSource(exec, () => 4, () => 16 * 1024 ** 3);
  const scheduler = new Scheduler({
    source,
    config: { ...DEFAULT_CONFIG, ...config },
    now: () => clock.now,
    every: () => () => {},
    after: clock.after,
    readCpu: () => ({ percent: 15, cores: [15], model: "Test CPU" }),
    readMemory: () => ({ totalBytes: 16 * 1024 ** 3, freeBytes: 8 * 1024 ** 3 }),
    info: () => ({ uptimeSec: 60, hostname: "test", arch: "x64" }),
    publish: () => {},
  });
  scheduler.sync();
  const step = async (ms) => {
    clock.advance(ms);
    return scheduler.tick();
  };
  return { clock, exec, statfsCalls, scheduler, step };
}

test("Windows: bar disk space reads via statfs every 30 s without starting PowerShell", async () => {
  const { exec, statfsCalls, scheduler, step } = setup("windows", { barCpu: false, barMemory: false, barDisk: true });
  scheduler.watchBar("bar-1", true);
  await step(2000);
  assert.equal(exec.children.length, 0);
  assert.deepEqual(statfsCalls, ["C:\\"]);
  assert.deepEqual(scheduler.sample.disk, {
    status: "ok",
    value: { mount: "C:", freeBytes: 25_000_000 * 4096, totalBytes: 100_000_000 * 4096 },
  });

  await step(10_000);
  assert.equal(statfsCalls.length, 1);
  await step(20_000);
  assert.equal(statfsCalls.length, 2);

  scheduler.setConfig({ ...DEFAULT_CONFIG, barCpu: false, barMemory: false, barDisk: false });
  await step(30_000);
  assert.equal(statfsCalls.length, 2);
});

test("Windows: bar battery reads every 10 s via helper and reports absent on desktops", async () => {
  const laptop = setup("windows", { barCpu: false, barMemory: false, barBattery: true });
  laptop.scheduler.watchBar("bar-1", true);
  await laptop.step(2000);
  assert.equal(laptop.exec.children.length, 1);
  assert.deepEqual(laptop.exec.children[0].lines.map((line) => line.split(" ")[1]), ["battery"]);
  assert.deepEqual(laptop.scheduler.sample.battery, { status: "ok", value: { percent: 72, charging: false, pluggedIn: false } });

  await laptop.step(4000);
  assert.equal(laptop.exec.children[0].lines.length, 1);
  await laptop.step(6000);
  assert.equal(laptop.exec.children[0].lines.length, 2);

  const desktop = setup(
    "windows",
    { barCpu: false, barMemory: false, barBattery: true },
    { answer: () => ({ present: false }) },
  );
  desktop.scheduler.watchBar("bar-1", true);
  await desktop.step(2000);
  assert.deepEqual(desktop.scheduler.sample.battery, { status: "absent" });
});

test("macOS: bar disk prefers osascript Foundation capacity, falls back to df -k /, and bar battery runs pmset", async () => {
  const macOutputs = {
    [MAC_COMMANDS.vmStat[0]]: fixture("mac/vm_stat.txt"),
    [MAC_COMMANDS.pmset[0]]: fixture("mac/pmset-charging.txt"),
    [MAC_COMMANDS.diskSpace[0]]: '{"total":494384795648,"free":94124244992}\n',
    [MAC_COMMANDS.df[0]]: fixture("mac/df-root.txt"),
  };
  const okRun = setup("macos", { barDisk: true, barBattery: true }, { outputs: macOutputs });
  okRun.scheduler.watchBar("bar-1", true);
  await okRun.step(2000);
  assert.deepEqual(okRun.scheduler.sample.disk, {
    status: "ok",
    value: { mount: "/", freeBytes: 94124244992, totalBytes: 494384795648 },
  });
  assert.deepEqual(okRun.scheduler.sample.battery, {
    status: "ok",
    value: { percent: 64, charging: true, pluggedIn: true },
  });
  assert.ok(!okRun.exec.runs.some((cmd) => cmd.startsWith("/bin/df")));

  okRun.scheduler.watch("page-1", true);
  await okRun.step(1000);
  okRun.scheduler.watch("page-1", false);
  await okRun.step(2000);
  assert.equal(okRun.scheduler.sample.disk.status, "ok", "closing the page keeps bar disk reading");
  assert.equal(okRun.scheduler.sample.battery.status, "ok", "closing the page keeps bar battery reading");

  const fallback = setup(
    "macos",
    { barDisk: true },
    {
      outputs: {
        ...macOutputs,
        [MAC_COMMANDS.diskSpace[0]]: new Error("osascript unavailable"),
      },
    },
  );
  fallback.scheduler.watchBar("bar-1", true);
  await fallback.step(2000);
  assert.deepEqual(fallback.scheduler.sample.disk, {
    status: "ok",
    value: { mount: "/", freeBytes: 87383260 * 1024, totalBytes: 482797652 * 1024 },
  });
});
