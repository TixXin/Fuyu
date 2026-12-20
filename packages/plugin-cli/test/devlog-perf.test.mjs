import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { dev, run } from "../src/index.mjs";
import { showDevLog, slowMsOption } from "../src/devlog/commands.mjs";
import { formatRecord } from "../src/devlog/format.mjs";
import { throttlePerf } from "../src/devlog/perf.mjs";
import { capture, copyFixture, tempDir } from "./helpers.mjs";

const at = new Date(2026, 11, 4, 9, 5, 7).getTime();
const slow = (ms, label = 'ctx.on("clipboard/changed")') => ({ at, kind: "perf", type: "slow", level: "warn", label, ms, thresholdMs: 50, where: "dist/host.js:14:7" });

function watchCapture(cwd) {
  const base = capture(cwd);
  const listeners = new Set();
  const notify = () => {
    for (const check of [...listeners]) check();
  };
  const wrap = (stream) => ({
    write: (text) => {
      stream.write(text);
      notify();
    },
  });
  return {
    io: { ...base.io, stdout: wrap(base.io.stdout), stderr: wrap(base.io.stderr) },
    stdout: base.stdout,
    stderr: base.stderr,
    notify,
    waitFor(check, failWith) {
      return new Promise((resolve, reject) => {
        const inspect = () => {
          const failure = failWith?.();
          if (failure) {
            listeners.delete(inspect);
            reject(failure);
            return;
          }
          if (check()) {
            listeners.delete(inspect);
            resolve();
          }
        };
        listeners.add(inspect);
        inspect();
      });
    },
  };
}

test("perf records read as start, slow and lag lines, and slow ones are yellow", () => {
  assert.equal(
    formatRecord({ at, kind: "perf", type: "startup", level: "info", ms: 48.2, importMs: 31, waitMs: 3, applyMs: 17.2 }),
    "09:05:07 start  started in 48.2 ms (import 31 ms, apply 17.2 ms)",
  );
  assert.equal(
    formatRecord({ at, kind: "perf", type: "startup", level: "info", ms: 2050, importMs: 30, waitMs: 2000, applyMs: 20 }),
    "09:05:07 start  started in 2050 ms (import 30 ms, waiting for services 2000 ms, apply 20 ms)",
  );
  assert.equal(formatRecord(slow(212)), '09:05:07 slow   ctx.on("clipboard/changed") at dist/host.js:14:7 blocked the plugin host for 212 ms (limit 50 ms)');
  assert.equal(formatRecord(slow(212), { color: true }).slice(0, 5), "\x1b[33m");
  assert.equal(
    formatRecord({ at, kind: "perf", type: "lag", level: "warn", ms: 230, suspects: [{ plugin: "@ann/other", label: "apply", ms: 220 }] }),
    "09:05:07 lag    event loop blocked 230 ms; slow at that moment: @ann/other apply 220 ms",
  );
  assert.match(formatRecord({ at, kind: "perf", type: "lag", level: "warn", ms: 230, suspects: [] }), /^09:05:07 lag {4}event loop blocked 230 ms, not inside a timed callback .*--inspect$/);
});

function fakeTimers() {
  const pending = new Map();
  let next = 0;
  return {
    setTimeout: (fn) => {
      pending.set(++next, fn);
      return next;
    },
    clearTimeout: (id) => pending.delete(id),
    fire: () => {
      const due = [...pending.entries()];
      pending.clear();
      for (const [, fn] of due) fn();
    },
    count: () => pending.size,
  };
}

test("the dev terminal prints the first slow call at once and folds repeats into one line per callback every few seconds", () => {
  const timers = fakeTimers();
  const printed = [];
  const perf = throttlePerf((record) => printed.push(formatRecord(record).slice(9)), { windowMs: 5000, timers });
  perf.push(slow(212));
  perf.push(slow(230));
  perf.push(slow(90));
  perf.push(slow(400, "ctx.setInterval()"));
  perf.push({ at, kind: "perf", type: "startup", level: "info", ms: 10, importMs: 5, waitMs: 0, applyMs: 5 });
  perf.push({ at, kind: "log", level: "info", source: "console", text: "hello" });
  assert.deepEqual(printed, [
    'slow   ctx.on("clipboard/changed") at dist/host.js:14:7 blocked the plugin host for 212 ms (limit 50 ms)',
    "slow   ctx.setInterval() at dist/host.js:14:7 blocked the plugin host for 400 ms (limit 50 ms)",
    "start  started in 10 ms (import 5 ms, apply 5 ms)",
    "info   hello",
  ]);
  printed.length = 0;
  timers.fire();
  assert.deepEqual(printed, ['slow   ctx.on("clipboard/changed") blocked 2 more times in the last 5 s, up to 230 ms']);
  printed.length = 0;
  timers.fire();
  assert.deepEqual(printed, [], "a quiet window prints nothing and ends the group");
  assert.equal(timers.count(), 0);
  perf.push(slow(60));
  assert.equal(printed.length, 1, "after a quiet window the next slow call prints in full again");
  perf.close();
  assert.equal(timers.count(), 0);
});

test("dev --slow-ms writes the threshold into the plugin's entry, and rejects a value that is not a whole number of milliseconds", async () => {
  assert.equal(slowMsOption(undefined), null);
  assert.equal(slowMsOption("120"), 120);
  for (const bad of ["0", "1.5", "abc", "60001"]) assert.throws(() => slowMsOption(bad), /--slow-ms takes a whole number/);
  const dir = copyFixture();
  const dataDir = tempDir();
  const out = capture(dir);
  assert.equal(await run(["dev", "--once", "--slow-ms", "120", "--data-dir", dataDir], out.io), 0, out.stderr());
  assert.match(readFileSync(join(dataDir, "plugins.yml"), "utf8"), /^ {2}slowMs: 120$/m);
  const again = capture(dir);
  assert.equal(await run(["dev", "--once", "--data-dir", dataDir], again.io), 0, again.stderr());
  assert.doesNotMatch(readFileSync(join(dataDir, "plugins.yml"), "utf8"), /slowMs/, "without the option the default applies again");
});

test("dev shows how long the plugin took to start and which code blocked the host", async () => {
  const dir = copyFixture("hello", (root) => {
    const host = join(root, "src/host.ts");
    writeFileSync(host, readFileSync(host, "utf8").replace('super(ctx, "hello");', 'super(ctx, "hello");\n    const until = performance.now() + 200;\n    while (performance.now() < until);'));
  });
  const dataDir = tempDir();
  const session = await dev(dir, { dataDir, once: true });
  const out = watchCapture(dir);
  const shown = showDevLog({ dataDir, id: session.id, io: out.io, out: { out: (text) => out.io.stdout.write(`${text}\n`), show: (path) => path } });
  const host = await startHost({ dir: dataDir, watch: true });
  let failure = null;
  const offStatus = host.watchStatus((list) => {
    const entry = list.find((item) => item.id === session.id);
    if (entry?.state === "failed") failure = new Error(entry.error ?? "plugin failed");
    shown.tick();
    out.notify();
  });
  const failWith = () => failure;
  try {
    await host.settle();
    shown.tick();
    await out.waitFor(() => /start +started in [\d.]+ ms \(import [\d.]+ ms, (waiting for services [\d.]+ ms, )?apply [\d.]+ ms\)/.test(out.stdout()), failWith);
    await out.waitFor(() => /slow +apply at \S+ blocked the plugin host for \d{3,}(\.\d)? ms \(limit 50 ms\)/.test(out.stderr()), failWith);
  } finally {
    offStatus();
    shown.close();
    await session.close({ clean: true });
    await host.stop();
  }
});
