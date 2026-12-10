import assert from "node:assert/strict";
import test from "node:test";
import { normalizeCalendarPrefs } from "../../../src/desktop/ui/features/calendar/calendarPrefs.ts";
import { shiftWeek, weekDayBuckets, weekDays, weekStartOf } from "../../../src/desktop/ui/features/calendar/weekView.ts";

const dayMs = (year, month, day, hour = 0, minute = 0) => new Date(year, month - 1, day, hour, minute).getTime();
const event = (title, startMs, endMs, fields = {}) => ({
  uid: title,
  title,
  startMs,
  endMs,
  allDay: false,
  location: null,
  meetingLink: null,
  calendar: "工作",
  ...fields,
});

test("weekStartOf aligns to Monday or Sunday across month and year boundaries", () => {
  const wed = dayMs(2026, 11, 18, 15, 30);
  assert.equal(weekStartOf(wed, "monday"), dayMs(2026, 11, 16));
  assert.equal(weekStartOf(wed, "sunday"), dayMs(2026, 11, 15));
  assert.equal(weekStartOf(dayMs(2026, 11, 22, 9), "monday"), dayMs(2026, 11, 16));
  assert.equal(weekStartOf(dayMs(2026, 11, 22, 9), "sunday"), dayMs(2026, 11, 22));
  assert.equal(weekStartOf(dayMs(2026, 1, 1, 10), "monday"), dayMs(2025, 12, 29));
});

test("weekDays and shiftWeek step cleanly across 7 calendar days", () => {
  const start = dayMs(2026, 12, 28);
  const days = weekDays(start);
  assert.equal(days.length, 7);
  assert.equal(days[0], dayMs(2026, 12, 28));
  assert.equal(days[6], dayMs(2027, 1, 3));
  assert.equal(shiftWeek(start, 1), dayMs(2027, 1, 4));
  assert.equal(shiftWeek(start, -1), dayMs(2026, 12, 21));
});

test("weekDayBuckets separates all-day and sorted timed events, filters festival labels, and keeps holiday marks", () => {
  const start = dayMs(2026, 10, 5);
  const days = weekDays(start);
  const events = [
    event("国庆节（休）", dayMs(2026, 10, 5), dayMs(2026, 10, 6), { allDay: true, calendar: "中国节假日" }),
    event("公司年会", dayMs(2026, 10, 5), dayMs(2026, 10, 7), { allDay: true }),
    event("下午评审", dayMs(2026, 10, 6, 15, 0), dayMs(2026, 10, 6, 16, 0)),
    event("早会", dayMs(2026, 10, 6, 9, 30), dayMs(2026, 10, 6, 10, 0)),
    event("国庆节（班）", dayMs(2026, 10, 10), dayMs(2026, 10, 11), { allDay: true, calendar: "中国节假日" }),
  ];
  const buckets = weekDayBuckets(events, days);
  assert.equal(buckets.length, 7);
  assert.equal(buckets[0].mark, "off");
  assert.deepEqual(buckets[0].allDay.map((item) => item.title), ["公司年会"]);
  assert.deepEqual(buckets[1].allDay.map((item) => item.title), ["公司年会"]);
  assert.deepEqual(buckets[1].timed.map((item) => item.title), ["早会", "下午评审"]);
  assert.equal(buckets[5].mark, "work");
  assert.deepEqual(buckets[5].allDay, []);
});

test("calendar prefs accept week agendaRange and persist it alongside existing ranges", () => {
  assert.equal(normalizeCalendarPrefs({ agendaRange: "week" }).agendaRange, "week");
  assert.equal(normalizeCalendarPrefs({ agendaRange: "sevenDays" }).agendaRange, "sevenDays");
  assert.equal(normalizeCalendarPrefs({ agendaRange: "twoDays" }).agendaRange, "twoDays");
  assert.equal(normalizeCalendarPrefs({ agendaRange: "month" }).agendaRange, "twoDays");
});
