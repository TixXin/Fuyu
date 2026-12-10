import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_CALENDAR_PREFS,
  normalizeCalendarPrefs,
  prepareCalendarEvents,
} from "../../../src/desktop/ui/features/calendar/calendarPrefs.ts";
import { eventCalendars, mergeDuplicateEvents } from "../../../src/desktop/ui/features/calendar/dedup.ts";
import { dayMark, eventsOn } from "../../../src/desktop/ui/features/calendar/monthView.ts";
import { dueMeetingBanner, upcomingMeeting } from "../../../src/desktop/ui/features/calendar/upcoming.ts";

const MIN = 60_000;
const dayMs = (year, month, day, hour = 0, minute = 0) => new Date(year, month - 1, day, hour, minute).getTime();

const makeEvent = (uid, title, startMs, endMs, fields = {}) => ({
  uid,
  title,
  startMs,
  endMs,
  allDay: false,
  location: null,
  meetingLink: null,
  calendar: "飞书",
  ...fields,
});

test("duplicate events from multiple sources merge by title, start/end time, allDay, and location", () => {
  const start = dayMs(2026, 12, 7, 10, 0);
  const end = dayMs(2026, 12, 7, 11, 0);
  const feishu = makeEvent("f1", "产品周会", start, end, {
    location: "3 楼大会议室",
    meetingLink: null,
    calendar: "飞书",
    free: true,
  });
  const outlook = makeEvent("o1", "  产品周会 ", start, end, {
    location: "3 楼大会议室 ",
    meetingLink: "https://vc.feishu.cn/j/123",
    calendar: "Outlook",
    free: false,
  });
  const sameTitleDifferentTime = makeEvent("o2", "产品周会", start + 60 * MIN, end + 60 * MIN, {
    location: "3 楼大会议室",
    calendar: "Outlook",
  });
  const sameTitleDifferentLocation = makeEvent("o3", "产品周会", start, end, {
    location: "5 楼会议室",
    calendar: "Google",
  });
  const sameTitleNoLocation = makeEvent("o4", "产品周会", start, end, {
    location: null,
    calendar: "iCloud",
  });
  const allDaySameTitle = makeEvent("o5", "产品周会", start, end, {
    allDay: true,
    location: "3 楼大会议室",
    calendar: "Outlook",
  });

  const merged = mergeDuplicateEvents([
    feishu,
    outlook,
    sameTitleDifferentTime,
    sameTitleDifferentLocation,
    sameTitleNoLocation,
    allDaySameTitle,
  ]);
  assert.equal(merged.length, 4);
  assert.equal(merged[0].uid, "f1");
  assert.equal(merged[0].calendar, "飞书");
  assert.deepEqual(merged[0].calendars, ["飞书", "Outlook", "iCloud"]);
  assert.equal(merged[0].location, "3 楼大会议室");
  assert.equal(merged[0].meetingLink, "https://vc.feishu.cn/j/123");
  assert.equal(merged[0].free, false);

  const reverseOrder = mergeDuplicateEvents([
    makeEvent("r1", "双端同步", start, end, { location: null, calendar: "Outlook" }),
    makeEvent("r2", "双端同步", start, end, { location: "Room A", calendar: "飞书" }),
  ]);
  assert.equal(reverseOrder.length, 1);
  assert.equal(reverseOrder[0].location, "Room A");
  assert.deepEqual(reverseOrder[0].calendars, ["Outlook", "飞书"]);

  const mergedAgain = mergeDuplicateEvents(merged);
  assert.deepEqual(mergedAgain, merged);
});

test("mergeDuplicateEvents skips todo events and untitled events, and combines both-null locations", () => {
  const start = dayMs(2026, 12, 7, 14, 0);
  const end = dayMs(2026, 12, 7, 14, 30);
  const events = [
    makeEvent("a1", "1:1 Sync", start, end, { calendar: "Feishu" }),
    makeEvent("a2", "1:1  sync", start, end, { calendar: "Outlook" }),
    makeEvent("todo:1", "1:1 Sync", start, end, { calendar: "待办" }),
    makeEvent("u1", "   ", start, end, { calendar: "Feishu" }),
    makeEvent("u2", "", start, end, { calendar: "Outlook" }),
  ];
  const merged = mergeDuplicateEvents(events);
  assert.equal(merged.length, 4);
  assert.deepEqual(eventCalendars(merged[0]), ["Feishu", "Outlook"]);
  assert.equal(merged[1].uid, "todo:1");
  assert.equal(merged[2].uid, "u1");
  assert.equal(merged[3].uid, "u2");
});

test("prepareCalendarEvents respects mergeDuplicateEvents toggle and filters hidden calendars before merging", () => {
  assert.equal(DEFAULT_CALENDAR_PREFS.mergeDuplicateEvents, true);
  assert.equal(normalizeCalendarPrefs({ mergeDuplicateEvents: false }).mergeDuplicateEvents, false);
  assert.equal(normalizeCalendarPrefs({}).mergeDuplicateEvents, true);

  const start = dayMs(2026, 12, 7, 10, 0);
  const end = dayMs(2026, 12, 7, 11, 0);
  const raw = [
    makeEvent("f1", "架构评审", start, end, { calendar: "飞书" }),
    makeEvent("o1", "架构评审", start, end, { calendar: "Outlook", location: null }),
    makeEvent("b1", "小明生日", dayMs(2026, 12, 7, 0, 0), dayMs(2026, 12, 8, 0, 0), { allDay: true, calendar: "生日" }),
    makeEvent("h1", "元旦（休）", dayMs(2026, 12, 7, 0, 0), dayMs(2026, 12, 8, 0, 0), { allDay: true, calendar: "中国节假日" }),
  ];

  const merged = prepareCalendarEvents(raw, {
    hideDeclined: true,
    customMeetingDomain: "",
    mergeDuplicateEvents: true,
  });
  assert.equal(merged.length, 3);
  assert.deepEqual(merged[0].calendars, ["飞书", "Outlook"]);

  const unmerged = prepareCalendarEvents(raw, {
    hideDeclined: true,
    customMeetingDomain: "",
    mergeDuplicateEvents: false,
  });
  assert.equal(unmerged.length, 4);

  const hiddenOutlookAndBirthdays = prepareCalendarEvents(raw, {
    hideDeclined: true,
    customMeetingDomain: "",
    hiddenCalendars: ["Outlook", "生日", "中国节假日"],
    mergeDuplicateEvents: true,
  });
  assert.equal(hiddenOutlookAndBirthdays.length, 1);
  assert.equal(hiddenOutlookAndBirthdays[0].calendar, "飞书");
  assert.equal(hiddenOutlookAndBirthdays[0].calendars, undefined);
  assert.equal(eventsOn(hiddenOutlookAndBirthdays, dayMs(2026, 12, 7)).length, 1);
  assert.equal(dayMark(hiddenOutlookAndBirthdays), null);

  const secondPass = prepareCalendarEvents(merged, {
    hideDeclined: true,
    customMeetingDomain: "",
    hiddenCalendars: ["Outlook"],
    mergeDuplicateEvents: true,
  });
  assert.equal(secondPass[0].calendar, "飞书");
  assert.equal(secondPass[0].calendars, undefined);
});

test("countdown and strong reminder fire only once for merged meetings and respect hidden/noCountdown calendars", () => {
  const now = dayMs(2026, 12, 7, 9, 55);
  const start = dayMs(2026, 12, 7, 10, 0);
  const end = dayMs(2026, 12, 7, 10, 30);
  const raw = [
    makeEvent("f1", "双端会议", start, end, { calendar: "飞书", meetingLink: null }),
    makeEvent("o1", "双端会议", start, end, { calendar: "Outlook", meetingLink: "https://vc.feishu.cn/j/999" }),
    makeEvent("b1", "生日派对", start - 2 * MIN, end, { calendar: "生日", meetingLink: "https://meet.google.com/aaa-bbbb-ccc" }),
  ];

  const prefs = normalizeCalendarPrefs({
    hiddenCalendars: ["生日"],
    noCountdownCalendars: ["Outlook"],
    countdownScope: "meetingsOnly",
    bannerEnabled: true,
    bannerMinutes: 5,
    mergeDuplicateEvents: true,
  });

  const upcoming = upcomingMeeting(raw, now, 10, prefs);
  assert.ok(upcoming);
  assert.equal(upcoming.event.title, "双端会议");
  assert.equal(upcoming.event.meetingLink, "https://vc.feishu.cn/j/999");
  assert.deepEqual(upcoming.event.calendars, ["飞书", "Outlook"]);

  const reminded = new Set();
  const firstBanner = dueMeetingBanner(raw, now, prefs, reminded);
  assert.ok(firstBanner);
  assert.equal(firstBanner.event.title, "双端会议");
  reminded.add(firstBanner.id);
  const secondBanner = dueMeetingBanner(raw, now + MIN, prefs, reminded);
  assert.equal(secondBanner, null);

  const allBlocked = normalizeCalendarPrefs({
    ...prefs,
    noCountdownCalendars: ["飞书", "Outlook"],
  });
  assert.equal(upcomingMeeting(raw, now, 10, allBlocked), null);
  assert.equal(dueMeetingBanner(raw, now, allBlocked, new Set()), null);
});
