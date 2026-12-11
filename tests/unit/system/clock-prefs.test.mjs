import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_CLOCK_PREFS,
  formatClockChip,
  msUntilNextTick,
  normalizeClockPrefs,
} from "../../../src/desktop/ui/features/system-widgets/clockPrefs.ts";

test("normalizeClockPrefs falls back on invalid values and keeps valid fields", () => {
  assert.deepEqual(normalizeClockPrefs(null), DEFAULT_CLOCK_PREFS);
  assert.deepEqual(
    normalizeClockPrefs({ format: "12h", showSeconds: true, dateMode: "dateWeekday", clickAction: "none", periodSize: "small" }),
    { format: "12h", showSeconds: true, dateMode: "dateWeekday", clickAction: "none", periodSize: "small" },
  );
  assert.deepEqual(
    normalizeClockPrefs({ format: "bogus", showSeconds: "yes", dateMode: "bad", clickAction: "nope", periodSize: "huge" }),
    DEFAULT_CLOCK_PREFS,
  );
});

test("msUntilNextTick aligns to the next minute or second boundary with a small floor", () => {
  assert.equal(msUntilNextTick(60_000 * 10 + 15_000, false), 45_000);
  assert.equal(msUntilNextTick(60_000 * 10 + 59_980, false), 60_020);
  assert.equal(msUntilNextTick(1_250, true), 750);
  assert.equal(msUntilNextTick(1_980, true), 1_020);
});

test("formatClockChip formats 24h time with optional seconds and date modes", () => {
  const sample = new Date(2026, 11, 9, 19, 5, 8);
  const plain = formatClockChip(sample, { format: "24h", showSeconds: false, dateMode: "none", clickAction: "calendar" }, "zh-CN");
  assert.equal(plain.date, "");
  assert.equal(plain.time, "19:05");
  assert.equal(plain.full, "19:05");

  const withSecAndDate = formatClockChip(sample, { format: "24h", showSeconds: true, dateMode: "short", clickAction: "calendar" }, "zh-CN");
  assert.equal(withSecAndDate.date, "12/09");
  assert.equal(withSecAndDate.time, "19:05:08");
  assert.equal(withSecAndDate.full, "12/09 19:05:08");

  const withWeekday = formatClockChip(sample, { format: "24h", showSeconds: false, dateMode: "dateWeekday", clickAction: "calendar" }, "en-US");
  assert.ok(withWeekday.date.startsWith("12/09 "));
  assert.equal(withWeekday.time, "19:05");
});

test("12-hour time splits AM/PM from the digits, keeping where the locale puts it", () => {
  const sample = new Date(2026, 11, 11, 17, 13, 47);
  const prefs = { ...DEFAULT_CLOCK_PREFS, format: "12h", showSeconds: true };
  const zh = formatClockChip(sample, prefs, "zh-CN");
  assert.equal(zh.parts.period, "下午");
  assert.equal(zh.parts.digits, "05:13:47");
  assert.equal(zh.parts.periodFirst, true);
  assert.equal(zh.time, "下午05:13:47");
  const en = formatClockChip(sample, prefs, "en-US");
  assert.equal(en.parts.period, "PM");
  assert.equal(en.parts.digits, "05:13:47");
  assert.equal(en.parts.periodFirst, false);
  const day = formatClockChip(sample, { ...DEFAULT_CLOCK_PREFS, format: "24h" }, "zh-CN");
  assert.deepEqual(day.parts, { period: "", digits: "17:13", periodFirst: false });
  assert.equal(DEFAULT_CLOCK_PREFS.periodSize, "same");
});
