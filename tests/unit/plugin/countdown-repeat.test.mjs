import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { buildCountdownList } from "../../../plugins/v3/official/countdown/src/countdownService.ts";
import { effectiveDate, readItem } from "../../../plugins/v3/official/countdown/src/days.ts";
import { apply } from "../../../plugins/v3/official/countdown/src/host.ts";
import { formatItemDate } from "../../../plugins/v3/official/countdown/src/labels.ts";
import { DEFAULT_SETTINGS, METHODS, barItem, normalizeStored, pageView } from "../../../plugins/v3/official/countdown/src/model.ts";
import { dueReminders } from "../../../plugins/v3/official/countdown/src/reminders.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const HOUR = 3_600_000;
const at = (y, m, d, h = 12) => new Date(y, m - 1, d, h, 0, 0).getTime();
const item = (id, date, extra = {}) => ({ id, title: id, date, pinned: false, kind: "countdown", repeat: false, bgRev: null, ...extra });
const monthly = (date, extra = {}) => item("month", date, { repeatRule: { every: "month" }, ...extra });
const weekly = (weekdays, date = "2026-01-01", extra = {}) => item("week", date, { repeatRule: { every: "week", weekdays }, ...extra });
const nobody = { day: "", ids: [] };

const systemZone = process.env.TZ;
const setZone = (zone) => {
  if (zone === undefined) delete process.env.TZ;
  else process.env.TZ = zone;
};
after(() => setZone(systemZone));

function inZone(zone, run) {
  const before = process.env.TZ;
  setZone(zone);
  try {
    run();
  } finally {
    setZone(before);
  }
}

test("monthly: the day comes round every month and rolls over the year", () => {
  assert.equal(effectiveDate(monthly("2026-01-15"), at(2026, 11, 14)), "2026-11-15");
  assert.equal(effectiveDate(monthly("2026-01-15"), at(2026, 11, 15)), "2026-11-15");
  assert.equal(effectiveDate(monthly("2026-01-15"), at(2026, 11, 16)), "2026-12-15");
  assert.equal(effectiveDate(monthly("2026-01-15"), at(2026, 12, 16)), "2027-01-15");
  assert.equal(effectiveDate(monthly("2027-03-15"), at(2026, 12, 16)), "2027-03-15", "a start in the future is the first time");
});

test("monthly on the 29th, 30th and 31st: short months use their last day, long months go back to the chosen day", () => {
  assert.equal(effectiveDate(monthly("2026-01-31"), at(2026, 2, 1)), "2026-02-28");
  assert.equal(effectiveDate(monthly("2026-01-31"), at(2026, 3, 1)), "2026-03-31");
  assert.equal(effectiveDate(monthly("2026-01-31"), at(2026, 4, 1)), "2026-04-30");
  assert.equal(effectiveDate(monthly("2026-01-31"), at(2026, 5, 1)), "2026-05-31");
  assert.equal(effectiveDate(monthly("2026-01-30"), at(2027, 2, 1)), "2027-02-28");
  assert.equal(effectiveDate(monthly("2026-01-30"), at(2028, 2, 1)), "2028-02-29");
  assert.equal(effectiveDate(monthly("2026-01-29"), at(2027, 2, 1)), "2027-02-28");
  assert.equal(effectiveDate(monthly("2026-01-29"), at(2028, 2, 28)), "2028-02-29");
  assert.equal(effectiveDate(monthly("2028-02-29"), at(2028, 3, 1)), "2028-03-29");
  assert.deepEqual(readItem(monthly("2026-01-31"), at(2026, 2, 28)), { type: "today" });
  assert.equal(effectiveDate(monthly("2026-01-31"), at(2100, 2, 1)), "2100-02-28", "2100 is not a leap year");
});

test("weekly: the nearest chosen day, today included, across weeks and years", () => {
  const monFri = weekly([1, 5]);
  assert.equal(effectiveDate(monFri, at(2026, 12, 23)), "2026-12-25");
  assert.equal(effectiveDate(monFri, at(2026, 12, 25)), "2026-12-25");
  assert.equal(effectiveDate(monFri, at(2026, 12, 26)), "2026-12-28");
  assert.equal(effectiveDate(monFri, at(2026, 12, 29)), "2027-01-01");
  assert.equal(effectiveDate(weekly([0]), at(2028, 2, 28)), "2028-03-05", "over a leap day");
  assert.equal(effectiveDate(weekly([1], "2027-02-03"), at(2026, 12, 23)), "2027-02-08", "never before the start date");
});

test("every hour of a year gives the same dates in every time zone, clock changes included", () => {
  const month = monthly("2026-01-31");
  const week = weekly([0, 3]);
  const shown = (zone) => {
    const days = [];
    inZone(zone, () => {
      const end = at(2027, 3, 31, 0);
      let last = "";
      for (let now = at(2026, 2, 1, 0); now < end; now += HOUR) {
        const day = new Date(now);
        const line = [day.getFullYear(), day.getMonth() + 1, day.getDate(), effectiveDate(month, now), effectiveDate(week, now), readItem(month, now).days ?? 0, readItem(week, now).days ?? 0].join(" ");
        if (line !== last) days.push(line);
        last = line;
      }
    });
    return days;
  };
  const utc = shown("UTC");
  assert.equal(utc.length, 423, "one answer per calendar day");
  assert.ok(utc.includes("2026 2 28 2026-02-28 2026-03-01 0 1"));
  for (const zone of ["America/New_York", "Europe/London", "Africa/Cairo", "Australia/Lord_Howe", "Asia/Shanghai"]) assert.deepEqual(shown(zone), utc, zone);
});

test("moving to another time zone follows the local calendar day", () => {
  const now = Date.UTC(2026, 11, 31, 20);
  const payday = monthly("2026-01-31");
  inZone("America/New_York", () => assert.deepEqual(readItem(payday, now), { type: "today" }));
  inZone("Asia/Shanghai", () => assert.deepEqual(readItem(payday, now), { type: "left", days: 30 }));
});

test("an anniversary keeps counting days while it repeats", () => {
  const together = monthly("2026-01-31", { kind: "anniversary" });
  assert.deepEqual(readItem(together, at(2026, 2, 28)), { type: "day", n: 29 });
  assert.deepEqual(dueReminders([together], DEFAULT_SETTINGS, nobody, at(2026, 2, 28)).map((due) => due.years), [0]);
  assert.deepEqual(readItem(weekly([1], "2026-12-25", { kind: "anniversary" }), at(2026, 12, 23)), { type: "left", days: 2 }, "before it starts it counts to the start");
});

test("reminders: on the day, ahead, and ahead of the next one while today is one too", () => {
  const day = (rule, now) => dueReminders([rule], DEFAULT_SETTINGS, nobody, now).map((due) => [due.type, due.date]);
  assert.deepEqual(day(monthly("2026-01-31"), at(2026, 4, 30)), [["day", "2026-04-30"]]);
  assert.deepEqual(day(weekly([1, 5]), at(2026, 12, 23)), []);
  assert.deepEqual(day(weekly([1, 5]), at(2026, 12, 25)), [["day", "2026-12-25"]]);

  const ahead = (rule, aheadDays, now) =>
    dueReminders([rule], { ...DEFAULT_SETTINGS, remindOnDay: false, remindAhead: true, aheadDays }, nobody, now).map((due) => [due.type, due.days, due.date]);
  assert.deepEqual(ahead(monthly("2026-01-31"), 3, at(2027, 2, 25)), [["ahead", 3, "2027-02-28"]]);
  assert.deepEqual(ahead(weekly([1, 5]), 3, at(2026, 12, 25)), [["ahead", 3, "2026-12-28"]]);
  assert.deepEqual(ahead(weekly([1]), 7, at(2026, 12, 21)), [["ahead", 7, "2026-12-28"]]);
  assert.deepEqual(ahead(weekly([1, 5]), 1, at(2026, 12, 25)), []);
});

test("the page, the collapsed bar and other plugins all see the next time, and it is never past", () => {
  const now = at(2026, 12, 23);
  const items = [item("trip", "2027-01-10"), monthly("2020-01-31"), weekly([1, 5], "2020-01-03")];
  const settings = { ...DEFAULT_SETTINGS, pastMode: "hide", barTarget: "nearest" };
  const view = pageView(items, settings, now);
  assert.deepEqual([view.hero, ...view.rows].map((entry) => entry.id), ["week", "month", "trip"]);
  assert.equal(barItem(items, settings, now).id, "week");
  assert.deepEqual(items.slice(1).map((entry) => formatItemDate(entry, now)), ["2026-12-31", "2026-12-25"]);

  const list = buildCountdownList({ items, settings, at: now });
  assert.equal(list.primaryId, "week");
  assert.deepEqual(
    list.items.map(({ effectiveDate: next, daysLeft, past, repeat, repeatRule }) => ({ next, daysLeft, past, repeat, repeatRule })),
    [
      { next: "2027-01-10", daysLeft: 18, past: false, repeat: false, repeatRule: undefined },
      { next: "2026-12-31", daysLeft: 8, past: false, repeat: false, repeatRule: { every: "month" } },
      { next: "2026-12-25", daysLeft: 2, past: false, repeat: false, repeatRule: { every: "week", weekdays: [1, 5] } },
    ],
  );
});

test("dates saved by older versions read back exactly as they were", () => {
  const lunar = { calendar: "lunar", lunar: { year: 1995, month: 8, day: 15 } };
  const stored = [
    { ...item("once", "2026-12-01"), backgroundDataUrl: null },
    { ...item("birthday", "1990-05-04", { repeat: true }), backgroundDataUrl: null },
    { ...item("mooncake", "1995-09-09", { ...lunar, repeat: true, kind: "anniversary" }), backgroundDataUrl: null },
  ];
  assert.deepEqual(normalizeStored({ items: stored }).items, stored);
});

function open(t, items, now = at(2026, 12, 23)) {
  const dataDir = mkdtempSync(join(tmpdir(), "fuyu-countdown-repeat-"));
  t.after(() => rmSync(dataDir, { recursive: true, force: true }));
  const file = join(dataDir, "countdown.json");
  writeFileSync(file, JSON.stringify({ items, remindAhead: true, aheadDays: 1 }));
  const notices = [];
  const services = { "messages/v1": { notify: async (notice) => notices.push(notice) } };
  const start = (options = {}) => runOfficialHost(t, apply, { now, dataDir, services, ...options });
  return { ...start(), start, notices, saved: () => JSON.parse(readFileSync(file, "utf8")).items };
}

test("host: a repeat is saved, survives a restart, and can be changed or switched off", async (t) => {
  const host = open(t, []);
  await host.call(METHODS.add, { title: "Card", date: "2026-10-31", repeat: false, repeatRule: { every: "month" } });
  const added = await host.call(METHODS.add, { title: "Stock", date: "2026-12-23", repeat: false, repeatRule: { every: "week", weekdays: [5, 1, 1, 9] } });
  assert.deepEqual(added.items.map((entry) => entry.repeatRule), [{ every: "month" }, { every: "week", weekdays: [1, 5] }]);

  const again = host.start();
  const { items } = await again.call(METHODS.snapshot);
  assert.deepEqual(items, added.items);

  const [card, stock] = items.map((entry) => entry.id);
  const renamed = await again.call(METHODS.update, { id: card, title: "Credit card" });
  assert.deepEqual([renamed.items[0].date, renamed.items[0].repeatRule], ["2026-10-31", { every: "month" }], "renaming keeps the repeat");
  const yearly = await again.call(METHODS.update, { id: card, repeat: true, repeatRule: null });
  assert.deepEqual([yearly.items[0].repeat, yearly.items[0].repeatRule], [true, undefined]);
  const once = await again.call(METHODS.update, { id: stock, repeat: false, repeatRule: null });
  assert.deepEqual([once.items[1].repeat, once.items[1].repeatRule], [false, undefined]);
  await assert.rejects(async () => again.call(METHODS.add, { title: "None", date: "2026-12-23", repeatRule: { every: "week", weekdays: [] } }), /repeat/i);
});

test("host: going back to an older version keeps every entry on a day it really falls on", async (t) => {
  const host = open(t, []);
  await host.call(METHODS.add, { title: "Card", date: "2026-10-31", repeat: false, repeatRule: { every: "month" } });
  await host.call(METHODS.add, { title: "Stock", date: "2026-12-23", repeat: false, repeatRule: { every: "week", weekdays: [1, 5] } });
  const seenByOldVersion = host.saved().map(({ title, date, repeat }) => ({ title, date, repeat }));
  assert.deepEqual(seenByOldVersion, [
    { title: "Card", date: "2026-10-31", repeat: false },
    { title: "Stock", date: "2026-12-25", repeat: false },
  ]);
});

test("host: an advance reminder names the coming date, not the first one", async (t) => {
  const host = open(t, [monthly("2026-01-31")], at(2027, 2, 27));
  await host.advance(6_000);
  assert.equal(host.notices.length, 1);
  assert.match(host.notices[0].body, /2027-02-28/);
});
