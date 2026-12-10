import assert from "node:assert/strict";
import test from "node:test";
import { nextOccurrenceDate, planNextOccurrence, readRecurrence, TODO_RECURRENCE_KINDS } from "../../../src/desktop/ui/features/todos/recurrence.ts";
import { parseTodoInlineSyntax } from "../../../src/desktop/ui/features/todos/inlineSyntax.ts";

const next = (date, kind, interval) => nextOccurrenceDate(date, interval ? { kind, interval } : { kind });

test("yearly todos come back on the same day, and 29 February falls back to the 28th", () => {
  assert.equal(next("2026-11-19", "yearly"), "2027-11-19");
  assert.equal(next("2026-11-19", "yearly", 2), "2028-11-19");
  assert.equal(next("2024-02-29", "yearly"), "2025-02-28");
  assert.equal(next("2027-12-31", "yearly"), "2028-12-31");
});

test("lunar yearly todos follow the lunar month and day", () => {
  assert.equal(next("2026-09-25", "lunarYearly"), "2027-09-15");
  assert.equal(next("2026-09-25", "lunarYearly", 2), "2028-10-03");
  assert.equal(next("2027-02-06", "lunarYearly"), "2028-01-26");
  assert.equal(next("2026-01-18", "lunarYearly"), "2027-01-07");
});

test("a leap month counts as its regular month, and day 30 moves to 29 in a short month", () => {
  assert.equal(next("2025-07-25", "lunarYearly"), "2026-07-14");
  assert.equal(next("2026-03-18", "lunarYearly"), "2027-03-07");
  assert.equal(next("2026-05-16", "lunarYearly"), "2027-05-05");
});

test("the new kinds survive reading and show up in the menu list", () => {
  assert.deepEqual(readRecurrence({ kind: "lunarYearly" }), { kind: "lunarYearly" });
  assert.deepEqual(readRecurrence({ kind: "yearly", interval: 2 }), { kind: "yearly", interval: 2 });
  assert.deepEqual(TODO_RECURRENCE_KINDS.slice(-2), ["yearly", "lunarYearly"]);
});

test("typing @每年 or @农历每年 after a todo sets the yearly kinds", () => {
  assert.deepEqual(parseTodoInlineSyntax("妈妈生日 @农历每年", "2026-11-19"), { title: "妈妈生日", recurrence: { kind: "lunarYearly" } });
  assert.deepEqual(parseTodoInlineSyntax("续费域名 @每年", "2026-11-19").recurrence, { kind: "yearly" });
  assert.deepEqual(parseTodoInlineSyntax("renew domain @Yearly", "2026-11-19").recurrence, { kind: "yearly" });
});

test("explicit yearly and lunarYearly month/day anchors survive short years and return on leap years", () => {
  assert.deepEqual(readRecurrence({ kind: "yearly", month: 2, monthDay: 29 }), { kind: "yearly", month: 2, monthDay: 29 });
  assert.deepEqual(readRecurrence({ kind: "yearly", month: 2, monthDay: 30 }), { kind: "yearly" });
  assert.deepEqual(readRecurrence({ kind: "yearly", month: 4, monthDay: 31 }), { kind: "yearly" });
  assert.deepEqual(readRecurrence({ kind: "yearly", month: 11 }), { kind: "yearly" });
  assert.deepEqual(readRecurrence({ kind: "lunarYearly", month: 12, monthDay: 30 }), { kind: "lunarYearly", month: 12, monthDay: 30 });
  assert.deepEqual(readRecurrence({ kind: "lunarYearly", month: 12, monthDay: 31 }), { kind: "lunarYearly" });

  const leapDay = { kind: "yearly", month: 2, monthDay: 29 };
  assert.equal(nextOccurrenceDate("2024-02-29", leapDay), "2025-02-28");
  assert.equal(nextOccurrenceDate("2025-02-28", leapDay), "2026-02-28");
  assert.equal(nextOccurrenceDate("2027-02-28", leapDay), "2028-02-29");
  assert.equal(nextOccurrenceDate("2026-05-10", { kind: "yearly", month: 11, monthDay: 19 }), "2026-11-19");
  assert.equal(nextOccurrenceDate("2026-12-06", { kind: "yearly", month: 3, monthDay: 8 }), "2027-03-08");

  const midAutumn = { kind: "lunarYearly", month: 8, monthDay: 15 };
  assert.equal(nextOccurrenceDate("2026-09-01", midAutumn), "2026-09-25");
  assert.equal(nextOccurrenceDate("2026-09-25", midAutumn), "2027-09-15");
});

test("lunarYearly day-30 anchors clamp to day 29 in short lunar months and return to day 30 in 30-day months without drifting", () => {
  const newYearEve = { kind: "lunarYearly", month: 12, monthDay: 30 };
  assert.equal(nextOccurrenceDate("2025-10-01", newYearEve), "2026-02-16");
  assert.equal(nextOccurrenceDate("2026-01-15", newYearEve), "2026-02-16");
  assert.equal(nextOccurrenceDate("2026-02-16", newYearEve), "2027-02-05");
  assert.equal(nextOccurrenceDate("2027-02-05", newYearEve), "2028-01-25");
  assert.equal(nextOccurrenceDate("2028-01-25", newYearEve), "2029-02-12");
  assert.equal(nextOccurrenceDate("2029-02-12", newYearEve), "2030-02-02");
  assert.equal(nextOccurrenceDate("2030-02-02", newYearEve), "2031-01-22");

  const sixthThirty = { kind: "lunarYearly", month: 6, monthDay: 30 };
  assert.equal(nextOccurrenceDate("2026-08-12", sixthThirty), "2027-08-01");
  assert.equal(nextOccurrenceDate("2027-08-01", sixthThirty), "2028-08-19");
  assert.equal(nextOccurrenceDate("2028-08-19", sixthThirty), "2029-08-09");

  const plan = planNextOccurrence(
    { title: "年夜饭", recurrence: { kind: "lunarYearly", month: 12, monthDay: 30, remaining: 3 } },
    [],
    "2026-02-16",
  );
  assert.deepEqual(plan, {
    title: "年夜饭",
    date: "2027-02-05",
    tags: { priority: undefined, color: undefined, recurrence: { kind: "lunarYearly", month: 12, monthDay: 30, remaining: 2 } },
  });
});

test("lunarYearly explicit anchors target the regular month once per lunar year without duplicating or skipping in leap-month years", () => {
  const sixthFifteen = { kind: "lunarYearly", month: 6, monthDay: 15 };
  assert.equal(nextOccurrenceDate("2025-06-01", sixthFifteen), "2025-07-09");
  assert.equal(nextOccurrenceDate("2025-07-09", sixthFifteen), "2026-07-28");
  assert.equal(nextOccurrenceDate("2025-07-25", sixthFifteen), "2026-07-28");
  assert.equal(nextOccurrenceDate("2025-08-08", sixthFifteen), "2026-07-28");
  assert.equal(nextOccurrenceDate("2025-08-22", sixthFifteen), "2026-07-28");

  const sixthThirty = { kind: "lunarYearly", month: 6, monthDay: 30 };
  assert.equal(nextOccurrenceDate("2025-07-24", sixthThirty), "2026-08-12");
  assert.equal(nextOccurrenceDate("2025-08-22", sixthThirty), "2026-08-12");

  const seventhFifteen = { kind: "lunarYearly", month: 7, monthDay: 15 };
  assert.equal(nextOccurrenceDate("2025-07-25", seventhFifteen), "2025-09-06");
});
