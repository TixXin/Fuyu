import assert from "node:assert/strict";
import test from "node:test";
import { dayKind, monthDay, shiftDate } from "../../../src/mobile/src/core/todoDays.ts";

test("shifting a date crosses month, year and leap-day boundaries", () => {
  assert.equal(shiftDate("2026-12-10", 1), "2026-12-11");
  assert.equal(shiftDate("2026-12-31", 1), "2027-01-01");
  assert.equal(shiftDate("2026-03-01", -1), "2026-02-28");
  assert.equal(shiftDate("2028-03-01", -1), "2028-02-29");
  assert.equal(shiftDate("2026-12-10", 0), "2026-12-10");
  assert.equal(shiftDate("not a date", 3), "not a date");
});

test("days before today are read-only history, days after are plans", () => {
  assert.equal(dayKind(-3), "past");
  assert.equal(dayKind(0), "today");
  assert.equal(dayKind(2), "future");
});

test("month and day come out as numbers for the label", () => {
  assert.deepEqual(monthDay("2026-01-05"), { m: 1, d: 5 });
  assert.equal(monthDay("2026-1-5"), null);
});
