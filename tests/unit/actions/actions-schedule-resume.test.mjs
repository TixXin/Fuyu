import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createActionScheduler } from "../../../src/desktop/ui/features/actions/host/scheduler.mjs";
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
    setTimer: () => 1,
    clearTimer: () => {},
    log: () => {},
  });
  return { clock, launched, scheduler };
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
  assert.equal(now().enabled, true, "missed while the computer was off, so still on");
  await run.scheduler.save({ ...once(8), id, enabled: false });
  assert.equal(now().offBy, "user");
  assert.equal((await move(10)).enabled, false, "switched off by hand after it was missed");
  run.scheduler.stop();
  run = setup(dir, records, at(8, 13));
  await run.scheduler.start();
  assert.equal(now().offBy, "user", "the reason survives a restart");
  run.scheduler.stop();

  const older = { enabled: false, trigger: { kind: "once", runAt: at(9, 9) }, updatedAt: at(8, 10), lastRun: { scheduledAt: at(7, 9) } };
  assert.equal(enabledAfterEdit(older, { kind: "once", runAt: at(10, 9) }, at(8, 12)), false, "data without a reason: switched off while the new time was still ahead");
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
