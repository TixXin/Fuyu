import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { apply } from "../../../plugins/v3/official/alarm/src/host.ts";
import { normalizeSnoozes } from "../../../plugins/v3/official/alarm/src/model.ts";
import { alarmsFrom } from "../../../plugins/v3/official/alarm/src/storage.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const PLUGIN = "@fuyu/alarm";
const EVERY_DAY = [0, 1, 2, 3, 4, 5, 6];
const at = (hours, minutes, seconds = 0) => new Date(2026, 10, 19, hours, minutes, seconds).getTime();

function start(t, { now, locale, shown = true } = {}) {
  const notices = [];
  const reminders = [];
  const host = runOfficialHost(t, apply, {
    now,
    locale,
    services: {
      "messages/v1": {
        notify: async (notice) => {
          notices.push(notice);
          return { shown, receivedAt: 0 };
        },
      },
      "reminders/v1": {
        push: async (reminder) => {
          reminders.push(reminder);
          return { shown: true };
        },
      },
    },
  });
  const press = (action) => host.emit("messages/v1", "action", { pluginId: PLUGIN, source: PLUGIN, action });
  const add = async (time, label, days = EVERY_DAY) => {
    const snap = await host.call("alarm:add", { time, label, days, tone: "chime" });
    return snap.alarms.find((item) => item.label === label).id;
  };
  return { ...host, notices, reminders, press, add, state: () => host.call("alarm:get") };
}

for (const locale of ["en", "zh-CN"]) {
  test(`${locale}: the buttons on a ringing alarm's notice snooze it and stop it`, async (t) => {
    const alarm = start(t, { now: at(7, 59), locale });
    await alarm.add("08:00", "Up");
    await alarm.advance(60_500);
    assert.equal((await alarm.state()).ringing?.label, "Up");
    assert.equal(alarm.reminders.length, 0, "a second notice would cover the one with the buttons");
    const [snooze, dismiss] = alarm.notices[0].actions;

    alarm.press(snooze);
    const snoozed = await alarm.state();
    assert.equal(snoozed.ringing, null);
    assert.equal(snoozed.snoozed?.alarm.label, "Up");

    await alarm.advance(5 * 60_000);
    assert.equal((await alarm.state()).ringing?.label, "Up");
    alarm.press(dismiss);
    const stopped = await alarm.state();
    assert.deepEqual([stopped.ringing, stopped.snoozed], [null, null]);
  });
}

test("snoozing from a notice left behind after the ringing ended still works", async (t) => {
  const alarm = start(t, { now: at(7, 59) });
  await alarm.add("08:00", "Up");
  await alarm.advance(2 * 60_000);
  assert.equal((await alarm.state()).ringing, null);
  alarm.press(alarm.notices[0].actions[0]);
  assert.equal((await alarm.state()).snoozed?.alarm.label, "Up");
});

test("a notice that could not be shown falls back to a reminder", async (t) => {
  const alarm = start(t, { now: at(7, 59), shown: false });
  await alarm.add("08:00", "Up");
  await alarm.advance(60_500);
  assert.deepEqual(alarm.reminders.map((item) => [item.title, item.snoozable]), [["Up", true]]);
});

test("stopping or snoozing one alarm leaves another alarm's snooze alone", async (t) => {
  const alarm = start(t, { now: at(7, 59) });
  await alarm.add("08:00", "First");
  await alarm.add("08:03", "Second");
  await alarm.advance(60_500);
  await alarm.call("alarm:snooze");
  await alarm.advance(3 * 60_000);
  assert.equal((await alarm.state()).ringing?.label, "Second");
  await alarm.call("alarm:dismiss");
  assert.equal((await alarm.state()).snoozed?.alarm.label, "First");
  await alarm.advance(2 * 60_000);
  assert.equal((await alarm.state()).ringing?.label, "First");
});

test("two snoozed alarms both ring again, also after a restart", async (t) => {
  const alarm = start(t, { now: at(7, 59) });
  await alarm.add("08:00", "First");
  await alarm.add("08:03", "Second");
  await alarm.advance(60_500);
  await alarm.call("alarm:snooze");
  await alarm.advance(3 * 60_000);
  await alarm.call("alarm:snooze");
  const { snoozes } = alarmsFrom(JSON.parse(readFileSync(join(alarm.dir, "alarms.json"), "utf8")));
  assert.deepEqual(snoozes.map((item) => item.alarm.label), ["First", "Second"]);
  assert.equal((await alarm.state()).snoozed.alarm.label, "First");
  await alarm.advance(2 * 60_000);
  assert.equal((await alarm.state()).ringing?.label, "First");
  await alarm.advance(3 * 60_000);
  assert.equal((await alarm.state()).ringing?.label, "Second");
});

test("a snooze saved by an older version still rings", () => {
  const old = { dueAt: 1000, alarm: { id: "a", time: "07:30", label: "Up", tone: "bell", firedAt: 1 } };
  assert.deepEqual(normalizeSnoozes(undefined, old), [old]);
  assert.deepEqual(normalizeSnoozes([], old), []);
});

test("switching an alarm off stops its ringing and its snooze", async (t) => {
  const alarm = start(t, { now: at(7, 59) });
  const id = await alarm.add("08:00", "Up");
  await alarm.advance(60_500);
  await alarm.call("alarm:snooze");
  const off = await alarm.call("alarm:toggle", { id });
  assert.deepEqual([off.ringing, off.snoozed], [null, null]);
  await alarm.advance(10 * 60_000);
  assert.equal(alarm.notices.length, 1);
});

test("a one-time alarm switched back on within its minute waits for the next day", async (t) => {
  const alarm = start(t, { now: at(7, 59) });
  const id = await alarm.add("08:00", "Up", []);
  await alarm.advance(60_500);
  await alarm.call("alarm:dismiss");
  await alarm.call("alarm:toggle", { id });
  await alarm.advance(5 * 60_000);
  assert.equal(alarm.notices.length, 1);
  await alarm.advance(24 * 60 * 60_000);
  assert.equal(alarm.notices.length, 2);
});

test("a short sleep that covers the whole alarm minute is reported as missed", async (t) => {
  const alarm = start(t, { now: at(7, 58, 30) });
  await alarm.add("08:00", "Up");
  await alarm.advance(80_000);
  alarm.sleep(75_000);
  await alarm.advance(60_000);
  assert.equal(alarm.notices.length, 1);
  assert.match(alarm.notices[0].title, /Missed/);
  assert.match(alarm.notices[0].body, /08:00 Up/);
  assert.deepEqual(alarm.notices[0].actions, []);
});
