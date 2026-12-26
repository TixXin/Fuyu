import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { SCHEDULES_FILE, createActionScheduler } from "../../../src/desktop/ui/features/actions/host/scheduler.mjs";
import { checkAction } from "../../../src/desktop/ui/features/actions/settings/validator.ts";
import { defaultStep, setStepField } from "../../../src/desktop/ui/features/actions/settings/draft.ts";
import * as schedule from "../../../src/desktop/ui/features/actions/schedule.ts";

const folders = [];
after(() => folders.forEach((folder) => rmSync(folder, { recursive: true, force: true })));

const at = (day, hour, minute = 0) => new Date(2026, 11, day, hour, minute, 0, 0).getTime();
const daily = { actionId: "local/a", enabled: true, trigger: { kind: "daily", hour: 9, minute: 0 }, catchUpMissed: true, notifyOnFailure: false };

function setup(dir, records, startMs) {
  const clock = { ms: startMs };
  const launched = [];
  const scheduler = createActionScheduler({
    dataDir: dir,
    records,
    launch: async (actionId) => {
      launched.push(clock.ms);
      return { runId: "r", actionId, state: "done", output: "", shown: [], ai: null, error: null };
    },
    onChanged: () => {},
    now: () => clock.ms,
    setTimer: () => ((clock.armed = true), 1),
    clearTimer: () => (clock.armed = false),
    log: () => {},
  });
  const stored = () => JSON.parse(readFileSync(join(dir, SCHEDULES_FILE), "utf8")).schedules;
  return { clock, launched, scheduler, stored };
}

const settle = () => new Promise((done) => setTimeout(done, 20));

test("times that passed while an action was switched off are not made up when it is switched on again", async () => {
  for (const restart of [false, true]) {
    const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
    folders.push(dir);
    const records = new Map([["local/a", { available: true, disabled: false, revoked: null }]]);
    let run = setup(dir, records, at(7, 8));
    await run.scheduler.start();
    await run.scheduler.save(daily);

    records.set("local/a", { available: true, disabled: true, revoked: null });
    run.scheduler.resync();
    await settle();
    if (restart) {
      run.scheduler.stop();
      run = setup(dir, records, at(8, 12));
      await run.scheduler.start();
    }
    run.clock.ms = at(9, 12);
    records.set("local/a", { available: true, disabled: false, revoked: null });
    run.scheduler.resync();
    run.clock.ms = at(9, 12, 1);
    await run.scheduler.tick();
    await settle();
    assert.deepEqual(run.launched, [], restart ? "after a restart" : "in one run");

    run.clock.ms = at(10, 9);
    await run.scheduler.tick();
    await settle();
    assert.deepEqual(run.launched, [at(10, 9)], "the next time runs as usual");
    run.scheduler.stop();
  }
});

test("times missed while the computer was off are still made up", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
  folders.push(dir);
  const records = new Map([["local/a", { available: true, disabled: false, revoked: null }]]);
  const before = setup(dir, records, at(7, 8));
  await before.scheduler.start();
  await before.scheduler.save(daily);
  before.scheduler.stop();
  const later = setup(dir, records, at(8, 12));
  await later.scheduler.start();
  await settle();
  assert.deepEqual(later.launched, [at(8, 12)]);
  later.scheduler.stop();
});

test("a one-time schedule that has run comes back on when it gets a new time", () => {
  const { enabledAfterEdit } = schedule;
  const ran = { enabled: false, trigger: { kind: "once", runAt: at(7, 9) }, lastRun: { scheduledAt: at(7, 9) } };
  const now = at(8, 8);
  assert.equal(enabledAfterEdit(ran, { kind: "once", runAt: at(9, 9) }, now), true);
  assert.equal(enabledAfterEdit(ran, daily.trigger, now), true);
  assert.equal(enabledAfterEdit(ran, ran.trigger, now), false, "a time that has passed stays off");
  assert.equal(enabledAfterEdit({ ...ran, lastRun: null }, { kind: "once", runAt: at(9, 9) }, now), false, "switched off by the user");
  assert.equal(enabledAfterEdit({ ...ran, trigger: daily.trigger }, daily.trigger, now), false);
});

test("a one-time schedule the user switched off stays off when its time changes, even if it ran before", async () => {
  const { enabledAfterEdit } = schedule;
  const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
  folders.push(dir);
  const once = (day) => ({ ...daily, trigger: { kind: "once", runAt: at(day, 9) }, catchUpMissed: false });
  const records = new Map([["local/a", { available: true, disabled: false, revoked: null }]]);
  let run = setup(dir, records, at(7, 8));
  await run.scheduler.start();
  const { id } = await run.scheduler.save(once(7));
  const now = () => run.scheduler.list().find((item) => item.id === id);
  const move = (day) => run.scheduler.save({ ...once(day), id, enabled: enabledAfterEdit(now(), once(day).trigger, run.clock.ms) });

  run.clock.ms = at(7, 9);
  await run.scheduler.tick();
  await settle();
  assert.deepEqual([now().enabled, now().offBy], [false, "run"]);
  run.clock.ms = at(7, 10);
  assert.equal((await move(6)).enabled, false, "a time already passed keeps it off");
  assert.equal((await move(8)).enabled, true, "and the next good time switches it on again");
  assert.equal(now().offBy, undefined);

  run.scheduler.stop();
  run = setup(dir, records, at(8, 12));
  await run.scheduler.start();
  await settle();
  assert.deepEqual([now().enabled, now().offBy], [false, "missed"], "missed while the computer was off");
  assert.equal((await move(9)).enabled, true, "a new time switches a missed one on again");
  await run.scheduler.save({ ...once(9), id, enabled: false });
  assert.equal(now().offBy, "user");
  assert.equal((await move(10)).enabled, false, "switched off by hand");
  run.scheduler.stop();
  run = setup(dir, records, at(8, 13));
  await run.scheduler.start();
  assert.equal(now().offBy, "user", "the reason survives a restart");
  run.scheduler.stop();

  const older = { enabled: false, trigger: { kind: "once", runAt: at(9, 9) }, updatedAt: at(8, 10), lastRun: { scheduledAt: at(7, 9) } };
  assert.equal(enabledAfterEdit(older, { kind: "once", runAt: at(10, 9) }, at(8, 12)), false, "data without a reason: switched off while the new time was still ahead");
});

test("a one-time schedule that was missed goes off and says so, however it was missed", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
  folders.push(dir);
  const on = { available: true, disabled: false, revoked: null };
  const records = new Map([["local/a", on]]);
  const once = (hour) => ({ ...daily, trigger: { kind: "once", runAt: at(7, hour) }, catchUpMissed: false });
  let run = setup(dir, records, at(7, 8));
  await run.scheduler.start();
  const seen = (id) => {
    const { enabled, offBy, lastRun } = run.scheduler.list().find((item) => item.id === id);
    return [enabled, offBy, lastRun];
  };
  const missed = [false, "missed", null];

  const asleep = await run.scheduler.save(once(9));
  run.clock.ms = at(7, 9, 30);
  await run.scheduler.tick();
  assert.deepEqual(seen(asleep.id), missed, "the computer slept through it");

  const paused = await run.scheduler.save(once(10));
  records.set("local/a", { ...on, disabled: true });
  run.scheduler.resync();
  run.clock.ms = at(7, 11);
  records.set("local/a", on);
  run.scheduler.resync();
  assert.deepEqual(seen(paused.id), missed, "the action was off at that time");

  const late = await run.scheduler.save(once(10));
  assert.deepEqual([late.enabled, late.offBy], [false, "missed"], "a time that has passed cannot be switched on");

  const kept = await run.scheduler.save(once(12));
  records.delete("local/a");
  run.clock.ms = at(7, 13);
  run.scheduler.resync();
  await run.scheduler.tick();
  assert.equal(seen(kept.id)[0], true, "actions that are not loaded say nothing about their schedules");
  records.set("local/a", on);
  run.scheduler.stop();

  run = setup(dir, records, at(7, 14));
  await run.scheduler.start();
  await settle();
  assert.deepEqual([seen(asleep.id), seen(kept.id)], [missed, missed], "and it is still there after a restart");
  assert.deepEqual(run.launched, []);
  run.scheduler.stop();
});

test("a one-time schedule counted as missed while the clock was ahead comes back when the clock is right, and still runs", async () => {
  const HOW = {
    tick: (run) => run.scheduler.tick(),
    resync: (run) => run.scheduler.resync(),
    restart: async (run, again) => (run.scheduler.stop(), (await again()).scheduler.list()),
  };
  for (const [how, correct] of Object.entries(HOW)) {
    const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
    folders.push(dir);
    const records = new Map([["local/a", { available: true, disabled: false, revoked: null }]]);
    const once = { ...daily, trigger: { kind: "once", runAt: at(7, 12) }, catchUpMissed: false };
    let run = setup(dir, records, at(7, 9));
    await run.scheduler.start();
    const { id } = await run.scheduler.save(once);
    run.clock.ms = at(7, 18);
    await run.scheduler.tick();
    const byHand = await run.scheduler.save(once);
    assert.deepEqual(run.stored().map((item) => [item.enabled, item.offBy]), [[false, "missed"], [false, "missed"]], how);
    assert.equal(run.clock.armed, true, `${how}: it keeps looking although nothing is on`);
    const again = async () => {
      run = setup(dir, records, at(7, 10));
      await run.scheduler.start();
      return run;
    };
    run.clock.ms = at(7, 10);
    await correct(run, again);
    await settle();
    assert.deepEqual(run.stored().map((item) => [item.enabled, item.offBy]), [[true, undefined], [true, undefined]], `${how}: on again and saved`);
    run.clock.ms = at(7, 11, 59);
    await run.scheduler.tick();
    run.clock.ms = at(7, 12);
    await run.scheduler.tick();
    await settle();
    assert.equal(run.launched.length, 2, `${how}: both run on time`);
    assert.deepEqual(run.stored().map((item) => [item.id, item.offBy]), [[id, "run"], [byHand.id, "run"]]);
    run.scheduler.stop();
  }
});

test("a missed one-time schedule that is given a new time but kept off is off by choice, and a long gone one needs no timer", async () => {
  const dir = mkdtempSync(join(tmpdir(), "actions-resume-"));
  folders.push(dir);
  const records = new Map([["local/a", { available: true, disabled: false, revoked: null }]]);
  const once = (day) => ({ ...daily, trigger: { kind: "once", runAt: at(day, 9) }, catchUpMissed: false });
  const run = setup(dir, records, at(7, 10));
  await run.scheduler.start();
  const { id } = await run.scheduler.save(once(7));
  assert.deepEqual([(await run.scheduler.save({ ...once(9), id, enabled: false })).offBy], ["user"]);
  await run.scheduler.tick();
  assert.equal(run.scheduler.list()[0].enabled, false, "the choice stays");
  await run.scheduler.save(once(7));
  run.clock.ms = at(8, 12);
  await run.scheduler.tick();
  assert.equal(run.clock.armed, false, "missed more than a day ago");
  run.scheduler.stop();
});

test("a replace step in the editor can delete what it finds", () => {
  let doc = { format: 1, id: "local/abcd1234", title: "Strip", accepts: { input: "text" }, steps: [] };
  doc = { ...doc, steps: [defaultStep("transform", doc)] };
  doc = setStepField(setStepField(doc, 0, "op", "replace"), 0, "pattern", "\\s+");
  assert.deepEqual(checkAction(doc).errors, [], "replacement left alone");
  doc = setStepField(setStepField(doc, 0, "replacement", "-"), 0, "replacement", "");
  assert.deepEqual([checkAction(doc).errors, doc.steps[0].replacement], [[], ""]);
  assert.equal("text" in setStepField(doc, 0, "text", "").steps[0], false, "other fields are still left out when empty");
});
