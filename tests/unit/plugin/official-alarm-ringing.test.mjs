import assert from "node:assert/strict";
import { test } from "node:test";
import { apply } from "../../../plugins/v3/official/alarm/src/host.ts";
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
