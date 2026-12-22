import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { actionsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { createActionScheduler, SCHEDULES_FILE } from "../../../src/desktop/ui/features/actions/host/scheduler.mjs";
import { createActionStore } from "../../../src/desktop/ui/features/actions/host/store.mjs";
import { latestDueBefore, nextOccurrence, nextOccurrences, parseCron, validateScheduleInput } from "../../../src/desktop/ui/features/actions/schedule.ts";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const localMs = (year, month, day, hour, minute, second = 0) => new Date(year, month - 1, day, hour, minute, second, 0).getTime();

test("parseCron validates 5-field expressions, normalizes Sunday 7 to 0, and rejects invalid syntax", () => {
  const ok = parseCron("*/15 9-17 1,15 * 1-5,7");
  assert.equal(ok.ok, true);
  assert.deepEqual([...ok.fields.minute], [0, 15, 30, 45]);
  assert.deepEqual([...ok.fields.hour], [9, 10, 11, 12, 13, 14, 15, 16, 17]);
  assert.deepEqual([...ok.fields.dom], [1, 15]);
  assert.equal(ok.fields.dow.has(0), true);
  assert.equal(ok.fields.dow.has(7), false);

  assert.equal(parseCron("0 9 * *").ok, false);
  assert.equal(parseCron("60 9 * * *").ok, false);
  assert.equal(parseCron("0 24 * * *").ok, false);
  assert.equal(parseCron("0 9 32 * *").ok, false);
  assert.equal(parseCron("0 9 * 13 *").ok, false);
  assert.equal(parseCron("*/0 9 * * *").ok, false);
  assert.equal(parseCron("10-5 9 * * *").ok, false);
});

test("nextOccurrences computes upcoming runs for once, interval, daily/weekly, and cron triggers", () => {
  const base = localMs(2026, 12, 7, 8, 30);

  assert.deepEqual(nextOccurrences({ kind: "once", runAt: localMs(2026, 12, 7, 9, 0) }, base, 3), [localMs(2026, 12, 7, 9, 0)]);
  assert.deepEqual(nextOccurrences({ kind: "once", runAt: localMs(2026, 12, 7, 8, 0) }, base, 3), []);

  assert.deepEqual(
    nextOccurrences({ kind: "interval", everyMinutes: 30, anchorAt: localMs(2026, 12, 7, 8, 0) }, base, 3),
    [localMs(2026, 12, 7, 9, 0), localMs(2026, 12, 7, 9, 30), localMs(2026, 12, 7, 10, 0)],
  );

  const friday = localMs(2026, 12, 11, 10, 0);
  assert.deepEqual(
    nextOccurrences({ kind: "daily", hour: 9, minute: 0, weekdays: [1, 2, 3, 4, 5] }, friday, 3),
    [localMs(2026, 12, 14, 9, 0), localMs(2026, 12, 15, 9, 0), localMs(2026, 12, 16, 9, 0)],
  );

  assert.deepEqual(
    nextOccurrences({ kind: "cron", expr: "30 9 * * 1-5" }, localMs(2026, 12, 11, 9, 30), 3),
    [localMs(2026, 12, 14, 9, 30), localMs(2026, 12, 15, 9, 30), localMs(2026, 12, 16, 9, 30)],
  );

  assert.equal(nextOccurrence({ kind: "cron", expr: "0 0 29 2 *" }, localMs(2026, 3, 1, 0, 0)), localMs(2028, 2, 29, 0, 0));
});

test("latestDueBefore returns only the most recent missed slot within (since, now]", () => {
  const daily = { kind: "daily", hour: 9, minute: 0 };
  assert.equal(latestDueBefore(daily, localMs(2026, 12, 7, 8, 0), localMs(2026, 12, 10, 10, 0)), localMs(2026, 12, 10, 9, 0));
  assert.equal(latestDueBefore(daily, localMs(2026, 12, 10, 9, 0), localMs(2026, 12, 10, 10, 0)), null);

  const interval = { kind: "interval", everyMinutes: 30, anchorAt: localMs(2026, 12, 7, 8, 0) };
  assert.equal(latestDueBefore(interval, localMs(2026, 12, 7, 8, 0), localMs(2026, 12, 7, 10, 15)), localMs(2026, 12, 7, 10, 0));

  const cron = { kind: "cron", expr: "0 9 * * 1-5" };
  assert.equal(latestDueBefore(cron, localMs(2026, 12, 11, 10, 0), localMs(2026, 12, 14, 11, 0)), localMs(2026, 12, 14, 9, 0));
});

test("validateScheduleInput normalizes valid schedules and reports field errors", () => {
  const valid = validateScheduleInput({ actionId: "local/ping", trigger: { kind: "daily", hour: 9, minute: 15, weekdays: [5, 1, 5] } });
  assert.equal(valid.ok, true);
  assert.deepEqual(valid.value.trigger, { kind: "daily", hour: 9, minute: 15, weekdays: [1, 5] });
  assert.equal(valid.value.enabled, true);
  assert.equal(valid.value.catchUpMissed, false);
  assert.equal(valid.value.notifyOnFailure, true);

  const invalid = validateScheduleInput({ actionId: "", trigger: { kind: "interval", everyMinutes: 0 } });
  assert.equal(invalid.ok, false);
  assert.ok(invalid.errors.some((item) => item.path === "actionId"));
  assert.ok(invalid.errors.some((item) => item.path === "trigger.everyMinutes"));
});

test("createActionScheduler fires on virtual clock, disables once schedules, and handles missed catch-up vs skip", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-scheduler-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const records = new Map([
    ["local/a", { available: true, disabled: false, revoked: null }],
    ["local/b", { available: true, disabled: false, revoked: null }],
  ]);
  const launched = [];
  const emitted = [];
  let clockMs = localMs(2026, 12, 7, 8, 0);
  const timers = new Map();
  let nextTimerId = 1;
  const setTimer = (fn, ms) => {
    const id = nextTimerId++;
    timers.set(id, { fn, at: clockMs + ms });
    return id;
  };
  const clearTimer = (id) => timers.delete(id);

  const scheduler = createActionScheduler({
    dataDir: dir,
    records,
    launch: async (actionId, options) => {
      launched.push({ actionId, options, at: clockMs });
      if (actionId === "local/b") {
        return { runId: "r-fail", actionId, state: "failed", output: null, shown: [], ai: null, error: { step: 1, type: "http", code: "network", message: "offline" } };
      }
      return { runId: "r-ok", actionId, state: "done", output: "ok", shown: [], ai: null, error: null };
    },
    emitRun: (event) => emitted.push(event),
    onChanged: () => {},
    now: () => clockMs,
    setTimer,
    clearTimer,
  });

  await scheduler.start();
  const onceEntry = await scheduler.save({
    actionId: "local/a",
    trigger: { kind: "once", runAt: localMs(2026, 12, 7, 8, 5) },
    catchUpMissed: false,
  });
  assert.equal(onceEntry.nextRuns.length, 1);

  const dailyCatchUp = await scheduler.save({
    actionId: "local/a",
    trigger: { kind: "daily", hour: 9, minute: 0 },
    catchUpMissed: true,
    notifyOnFailure: true,
  });
  const dailySkip = await scheduler.save({
    actionId: "local/b",
    trigger: { kind: "daily", hour: 9, minute: 0 },
    catchUpMissed: false,
    notifyOnFailure: true,
  });

  clockMs = localMs(2026, 12, 7, 8, 5);
  await scheduler.tick();
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(launched.length, 1);
  assert.equal(launched[0].actionId, "local/a");
  assert.equal(scheduler.list().find((item) => item.id === onceEntry.id)?.enabled, false);

  clockMs = localMs(2026, 12, 7, 10, 30);
  await scheduler.tick();
  await new Promise((resolve) => setTimeout(resolve, 10));
  const afterWake = scheduler.list();
  const caught = afterWake.find((item) => item.id === dailyCatchUp.id);
  const skipped = afterWake.find((item) => item.id === dailySkip.id);
  assert.equal(caught?.lastRun?.state, "done");
  assert.equal(caught?.lastRun?.catchUp, true);
  assert.equal(skipped?.lastRun, null);

  await scheduler.runNow(dailySkip.id);
  const failedState = scheduler.list().find((item) => item.id === dailySkip.id);
  assert.equal(failedState?.lastRun?.state, "failed");
  assert.equal(failedState?.lastRun?.error, "offline");
  assert.equal(emitted.length, 0);

  scheduler.stop();
  const persisted = JSON.parse(readFileSync(join(dir, SCHEDULES_FILE), "utf8"));
  assert.equal(persisted.schedules.length, 3);

  const restarted = createActionScheduler({
    dataDir: dir,
    records,
    launch: async (actionId, options) => {
      launched.push({ actionId, options, at: clockMs, restarted: true });
      return { runId: "r-boot", actionId, state: "done", output: "boot", shown: [], ai: null, error: null };
    },
    emitRun: () => {},
    onChanged: () => {},
    now: () => clockMs,
    setTimer,
    clearTimer,
  });
  clockMs = localMs(2026, 12, 8, 10, 0);
  await restarted.start();
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(launched.filter((item) => item.restarted).length, 1);
  assert.equal(restarted.list().find((item) => item.id === dailyCatchUp.id)?.lastRun?.catchUp, true);
  restarted.stop();
});

test("actions/v1 host exposes schedule CRUD, immediate run, and cascades on action removal", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-schedule-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const dataDir = join(dir, "data");
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.id !== undefined) toHost.write(`${JSON.stringify({ jsonrpc: "2.0", id: message.id, result: {} })}\n`);
  });
  const host = await startHost({ dir, dataDir, builtins: BUILTINS, rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) });
  cleanup.push(() => host.stop());
  await host.settle();
  let actions;
  await host.ctx.plugin({
    name: "schedule-caller",
    apply: (ctx) => {
      actions = ctx.services.get(actionsV1);
    },
  });
  assert.ok(actions);
  actions = new Proxy({}, { get: (_, method) => (params) => host.serviceHub.callFromWindow({ service: "actions/v1", method, params }, "settings") });

  await actions.save({
    doc: {
      format: 1,
      id: "local/echo0001",
      title: { "zh-CN": "每日问候", en: "Daily greeting" },
      accepts: { input: "none" },
      steps: [{ type: "transform", op: "template", text: "hello {{today}}" }],
    },
  });

  const created = await actions.saveSchedule({
    schedule: {
      actionId: "local/echo0001",
      trigger: { kind: "cron", expr: "0 9 * * 1-5" },
      catchUpMissed: true,
      notifyOnFailure: true,
    },
  });
  assert.equal(created.actionId, "local/echo0001");
  assert.equal(created.nextRuns.length, 3);
  assert.equal(created.actionAvailable, true);

  const runResult = await actions.runSchedule({ id: created.id });
  assert.equal(runResult.state, "done");
  assert.match(runResult.output ?? "", /^hello \d{4}-\d{2}-\d{2}$/);

  const listed = await actions.listSchedules();
  assert.equal(listed.schedules.length, 1);
  assert.equal(listed.schedules[0].lastRun?.state, "done");

  await actions.remove({ id: "local/echo0001" });
  const afterRemove = await actions.listSchedules();
  assert.equal(afterRemove.schedules.length, 0);
});

test("createActionScheduler.start prunes only its own stale temp files older than one hour", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-scheduler-prune-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const nowMs = Date.UTC(2026, 11, 13, 12, 0, 0);
  const oldSec = Math.floor((nowMs - 2 * 60 * 60 * 1000) / 1000);
  const freshSec = Math.floor((nowMs - 30 * 60 * 1000) / 1000);

  const staleTs = join(dir, "schedules.json.12345.1700000000000.tmp");
  const stalePid = join(dir, "schedules.json.9999.tmp");
  const freshTs = join(dir, "schedules.json.12345.1700000009999.tmp");
  const otherTmp = join(dir, "notes.json.12345.1700000000000.tmp");
  const weirdSuffix = join(dir, "schedules.json.backup.tmp");
  const staleDir = join(dir, "schedules.json.5555.1700000000000.tmp");

  for (const file of [staleTs, stalePid, otherTmp, weirdSuffix]) {
    writeFileSync(file, "partial");
    utimesSync(file, oldSec, oldSec);
  }
  writeFileSync(freshTs, "partial");
  utimesSync(freshTs, freshSec, freshSec);
  mkdirSync(staleDir);
  utimesSync(staleDir, oldSec, oldSec);

  const scheduler = createActionScheduler({
    dataDir: dir,
    records: new Map(),
    launch: async () => ({ state: "done" }),
    onChanged: () => {},
    now: () => nowMs,
  });
  await scheduler.start();
  scheduler.stop();

  assert.equal(existsSync(staleTs), false);
  assert.equal(existsSync(stalePid), false);
  assert.equal(existsSync(freshTs), true);
  assert.equal(existsSync(otherTmp), true);
  assert.equal(existsSync(weirdSuffix), true);
  assert.equal(existsSync(staleDir), true);

  const actionsSubdir = join(dir, "actions");
  mkdirSync(actionsSubdir, { recursive: true });
  const staleState = join(dir, "state.json.2222.tmp");
  const staleAction = join(actionsSubdir, "local~demo.fuyu-action.json.2222.3.tmp");
  const freshAction = join(actionsSubdir, "local~demo.fuyu-action.json.2222.4.tmp");
  const foreignAction = join(actionsSubdir, "readme.tmp");
  for (const file of [staleState, staleAction, foreignAction]) {
    writeFileSync(file, "partial");
    utimesSync(file, oldSec, oldSec);
  }
  writeFileSync(freshAction, "partial");
  utimesSync(freshAction, freshSec, freshSec);

  const store = createActionStore(dir);
  const removed = await store.pruneTemps({ now: () => nowMs });
  assert.equal(removed, 2);
  assert.equal(existsSync(staleState), false);
  assert.equal(existsSync(staleAction), false);
  assert.equal(existsSync(freshAction), true);
  assert.equal(existsSync(foreignAction), true);
});
