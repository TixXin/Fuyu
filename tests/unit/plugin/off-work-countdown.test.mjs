import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { check, installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import {
  DEFAULT_SETTINGS,
  METHODS,
  normalizeSettings,
} from "../../../plugins/v3/official/off-work-countdown/src/model.ts";
import {
  computeNextPayday,
  countWorkdaysInMonth,
  evaluateOffWork,
  formatBarClock,
  formatHeroClock,
  isBigWeekDate,
  isWorkdayDate,
} from "../../../plugins/v3/official/off-work-countdown/src/schedule.ts";
import {
  fetchYearHolidays,
  flattenHolidayCache,
  normalizeHolidayCache,
  parseHolidayCnPayload,
  targetHolidayYears,
} from "../../../plugins/v3/official/off-work-countdown/src/holidays.ts";
import { BUBBLE_MS, bubbleDue } from "../../../plugins/v3/official/off-work-countdown/src/bubble.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/off-work-countdown", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-offwork-test-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const localAt = (year, month, day, hour = 0, minute = 0, second = 0) =>
  new Date(year, month - 1, day, hour, minute, second, 0).getTime();

test("rest modes handle double, single, and alternate big/small weeks with anchor", () => {
  const doubleSettings = { restMode: "double", bigWeekAnchor: "2026-01-05", useHolidays: false };
  assert.equal(isWorkdayDate(2026, 1, 9, doubleSettings), true);
  assert.equal(isWorkdayDate(2026, 1, 10, doubleSettings), false);
  assert.equal(isWorkdayDate(2026, 1, 11, doubleSettings), false);

  const singleSettings = { restMode: "single", bigWeekAnchor: "2026-01-05", useHolidays: false };
  assert.equal(isWorkdayDate(2026, 1, 10, singleSettings), true);
  assert.equal(isWorkdayDate(2026, 1, 11, singleSettings), false);

  const altSettings = { restMode: "alternate", bigWeekAnchor: "2026-01-05", useHolidays: false };
  assert.equal(isBigWeekDate(2026, 1, 10, "2026-01-05"), true);
  assert.equal(isWorkdayDate(2026, 1, 10, altSettings), false);
  assert.equal(isBigWeekDate(2026, 1, 17, "2026-01-05"), false);
  assert.equal(isWorkdayDate(2026, 1, 17, altSettings), true);
  assert.equal(isWorkdayDate(2026, 1, 18, altSettings), false);
  assert.equal(isBigWeekDate(2026, 1, 3, "2026-01-05"), false);
  assert.equal(isWorkdayDate(2026, 1, 3, altSettings), true);
  assert.equal(isBigWeekDate(2025, 12, 27, "2026-01-05"), true);
  assert.equal(isWorkdayDate(2025, 12, 27, altSettings), false);
});

test("statutory holidays and makeup workdays override base rest mode only when enabled", () => {
  const holidays = {
    "2026-10-01": { date: "2026-10-01", name: "国庆节", isOffDay: true },
    "2026-10-02": { date: "2026-10-02", name: "国庆节", isOffDay: true },
    "2026-10-10": { date: "2026-10-10", name: "国庆节", isOffDay: false },
  };
  const on = { restMode: "double", bigWeekAnchor: "2026-01-05", useHolidays: true };
  assert.equal(isWorkdayDate(2026, 10, 1, on, holidays), false);
  assert.equal(isWorkdayDate(2026, 10, 10, on, holidays), true);

  const off = { ...on, useHolidays: false };
  assert.equal(isWorkdayDate(2026, 10, 1, off, holidays), true);
  assert.equal(isWorkdayDate(2026, 10, 10, off, holidays), false);
});

test("four-state evaluation covers lunch countdown, off-work, after-work, rest-day and progress", () => {
  const settings = normalizeSettings({
    workStart: "09:00",
    workEnd: "18:00",
    lunchEnabled: true,
    lunchStart: "12:00",
    lunchEnd: "13:30",
    showLunchCountdown: true,
    restMode: "double",
    useHolidays: true,
  });

  const morning = evaluateOffWork(localAt(2026, 11, 19, 10, 30, 0), settings);
  assert.equal(morning.phase, "to-lunch");
  assert.equal(morning.remainingMs, 90 * 60_000);
  assert.equal(morning.offWorkRemainingMs, 450 * 60_000);
  assert.equal(morning.inLunch, false);
  assert.equal(Number(morning.workProgress.toFixed(4)), Number((1.5 / 7.5).toFixed(4)));

  const morningNoLunchCountdown = evaluateOffWork(
    localAt(2026, 11, 19, 10, 30, 0),
    { ...settings, showLunchCountdown: false },
  );
  assert.equal(morningNoLunchCountdown.phase, "to-off-work");
  assert.equal(morningNoLunchCountdown.remainingMs, 450 * 60_000);

  const duringLunch = evaluateOffWork(localAt(2026, 11, 19, 12, 45, 0), settings);
  assert.equal(duringLunch.phase, "to-off-work");
  assert.equal(duringLunch.inLunch, true);
  assert.equal(Number(duringLunch.workProgress.toFixed(4)), Number((3 / 7.5).toFixed(4)));

  const afternoon = evaluateOffWork(localAt(2026, 11, 19, 15, 0, 0), settings);
  assert.equal(afternoon.phase, "to-off-work");
  assert.equal(afternoon.inLunch, false);
  assert.equal(afternoon.remainingMs, 180 * 60_000);
  assert.equal(Number(afternoon.workProgress.toFixed(4)), Number((4.5 / 7.5).toFixed(4)));

  const beforeWork = evaluateOffWork(localAt(2026, 11, 19, 8, 15, 0), settings);
  assert.equal(beforeWork.phase, "after-work");
  assert.equal(beforeWork.beforeWork, true);
  assert.equal(beforeWork.remainingMs, 45 * 60_000);
  assert.equal(beforeWork.workProgress, 0);

  const fridayEvening = evaluateOffWork(localAt(2026, 11, 20, 19, 0, 0), settings);
  assert.equal(fridayEvening.phase, "after-work");
  assert.equal(fridayEvening.beforeWork, false);
  assert.equal(fridayEvening.targetAt, localAt(2026, 11, 23, 9, 0, 0));
  assert.equal(fridayEvening.restDaysRemaining, 2);

  const holidays = {
    "2026-10-01": { date: "2026-10-01", name: "国庆节", isOffDay: true },
    "2026-10-02": { date: "2026-10-02", name: "国庆节", isOffDay: true },
  };
  const holiday = evaluateOffWork(localAt(2026, 10, 1, 10, 0, 0), settings, holidays);
  assert.equal(holiday.phase, "rest-day");
  assert.equal(holiday.holidayName, "国庆节");
  assert.equal(holiday.restDaysRemaining, 4);
  assert.equal(holiday.targetAt, localAt(2026, 10, 5, 9, 0, 0));
});

test("clock-out bubble is off by default and shows only for a few minutes after clock-out on a workday", () => {
  assert.equal(DEFAULT_SETTINGS.offWorkBubble, false);
  assert.equal(normalizeSettings({}).offWorkBubble, false);
  assert.equal(normalizeSettings({ offWorkBubble: "yes" }, { ...DEFAULT_SETTINGS, offWorkBubble: true }).offWorkBubble, true);
  const settings = normalizeSettings({ workEnd: "18:00", restMode: "double", useHolidays: false, offWorkBubble: true });
  const due = (at, options = settings) => bubbleDue(evaluateOffWork(at, options), options, at);
  const clockOut = localAt(2026, 11, 19, 18, 0, 0);
  assert.equal(due(clockOut - 1_000), false);
  assert.equal(due(clockOut), true);
  assert.equal(due(clockOut + BUBBLE_MS - 1_000), true);
  assert.equal(due(clockOut + BUBBLE_MS), false);
  assert.equal(due(clockOut, { ...settings, offWorkBubble: false }), false);
  assert.equal(due(localAt(2026, 11, 21, 18, 0, 30)), false);
});

test("payday adjustment handles rest days, month-end clamping and year rollover", () => {
  const base = { ...DEFAULT_SETTINGS, paydayEnabled: true, restMode: "double", useHolidays: false };

  const before = computeNextPayday(localAt(2026, 11, 10, 9, 0), { ...base, paydayDay: 15, paydayAdjust: "before" });
  assert.deepEqual(before, { date: "2026-11-13", daysLeft: 3, isToday: false, adjusted: true });

  const afterAdj = computeNextPayday(localAt(2026, 11, 10, 9, 0), { ...base, paydayDay: 15, paydayAdjust: "after" });
  assert.deepEqual(afterAdj, { date: "2026-11-16", daysLeft: 6, isToday: false, adjusted: true });

  const none = computeNextPayday(localAt(2026, 11, 10, 9, 0), { ...base, paydayDay: 15, paydayAdjust: "none" });
  assert.deepEqual(none, { date: "2026-11-15", daysLeft: 5, isToday: false, adjusted: false });

  const today = computeNextPayday(localAt(2026, 11, 13, 14, 0), { ...base, paydayDay: 15, paydayAdjust: "before" });
  assert.deepEqual(today, { date: "2026-11-13", daysLeft: 0, isToday: true, adjusted: true });

  const febClamp = computeNextPayday(localAt(2026, 2, 20, 9, 0), { ...base, paydayDay: 31, paydayAdjust: "before" });
  assert.deepEqual(febClamp, { date: "2026-02-27", daysLeft: 7, isToday: false, adjusted: true });

  const decRoll = computeNextPayday(localAt(2026, 12, 20, 9, 0), { ...base, paydayDay: 15, paydayAdjust: "none" });
  assert.deepEqual(decRoll, { date: "2027-01-15", daysLeft: 26, isToday: false, adjusted: false });
});

test("daily earnings scales by actual workdays in month and effective shift progress", () => {
  const settings = normalizeSettings({
    ...DEFAULT_SETTINGS,
    showEarnings: true,
    monthlySalary: 21000,
    restMode: "double",
    useHolidays: false,
  });
  assert.equal(countWorkdaysInMonth(2026, 11, settings), 21);
  const midShift = evaluateOffWork(localAt(2026, 11, 19, 14, 15, 0), settings);
  assert.ok(midShift.earnings);
  assert.equal(midShift.earnings.workdaysInMonth, 21);
  assert.equal(midShift.earnings.dailyRate, 1000);
  assert.equal(Number(midShift.earnings.earned.toFixed(2)), 500);

  const weekend = evaluateOffWork(localAt(2026, 11, 21, 12, 0, 0), settings);
  assert.equal(weekend.earnings?.earned, 0);

  assert.equal(formatHeroClock(2 * 3600_000 + 5 * 60_000 + 9_000, true, "zh-CN"), "02:05:09");
  assert.equal(formatBarClock(2 * 86_400_000 + 3 * 3600_000, false, "en"), "2d 3h");
});

test("holiday parser and multi-mirror fetcher fall back cleanly on failure", async () => {
  const parsed = parseHolidayCnPayload(
    { year: 2026, days: [{ date: "2026-01-01", name: "元旦", isOffDay: true }, { date: "bad", isOffDay: true }] },
    2026,
  );
  assert.deepEqual(parsed, [{ date: "2026-01-01", name: "元旦", isOffDay: true }]);
  assert.equal(parseHolidayCnPayload({ year: 2025, days: [] }, 2026), null);

  assert.deepEqual(targetHolidayYears(localAt(2026, 5, 1)), [2026]);
  assert.deepEqual(targetHolidayYears(localAt(2026, 11, 1)), [2026, 2027]);

  const tried = [];
  const data = await fetchYearHolidays(
    2026,
    async (url) => {
      tried.push(String(url));
      if (tried.length === 1) return { ok: false, status: 503, json: async () => ({}) };
      if (tried.length === 2) throw new Error("network down");
      return {
        ok: true,
        status: 200,
        json: async () => ({ year: 2026, days: [{ date: "2026-01-01", name: "元旦", isOffDay: true }] }),
      };
    },
    undefined,
    12345,
  );
  assert.equal(tried.length, 3);
  assert.equal(data.source, "github");
  assert.equal(data.days.length, 1);

  const normalized = normalizeHolidayCache({ "2026": data, invalid: { days: [] } });
  assert.equal(flattenHolidayCache(normalized)["2026-01-01"].name, "元旦");

  await assert.rejects(
    () =>
      fetchYearHolidays(2026, async () => {
        throw new Error("offline");
      }),
    /jsdelivr: offline; fastly: offline; github: offline/,
  );
});

test("@fuyu/off-work-countdown passes strict official checks, packs cleanly, and persists settings in startHost", async () => {
  const result = await check(PLUGIN_DIR, { official: true, market: true, listing: "error" });
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  assert.deepEqual(result.errors, []);
  assert.deepEqual(result.warnings, []);

  const packed = await pack(PLUGIN_DIR, {
    official: true,
    outDir: join(scratch, "built"),
    packDir: join(scratch, "packed"),
  });
  assert.equal(packed.manifest.name, "@fuyu/off-work-countdown");

  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  const installed = installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  assert.equal(installed.id, "@fuyu/off-work-countdown");

  let host = null;
  try {
    host = await startHost({ dir: hostDir, appVersion: "0.4.0" });
    await host.settle();
    const initial = await host.ctx.clients.call("@fuyu/off-work-countdown", METHODS.snapshot);
    assert.equal(initial.settings.workStart, "09:00");
    assert.equal(initial.settings.showInBar, true);
    assert.equal(initial.settings.offWorkBubble, false);

    const updated = await host.ctx.clients.call("@fuyu/off-work-countdown", METHODS.setSettings, {
      workEnd: "19:00",
      restMode: "alternate",
      useHolidays: false,
      showInBar: false,
      showEarnings: true,
      monthlySalary: 18000,
    });
    assert.equal(updated.settings.workEnd, "19:00");
    assert.equal(updated.settings.restMode, "alternate");
    assert.equal(updated.settings.showInBar, false);
    assert.equal(updated.settings.showEarnings, true);

    const configFile = join(hostDir, "data", "@fuyu", "off-work-countdown", "config.json");
    assert.equal(existsSync(configFile), true);
    const saved = JSON.parse(readFileSync(configFile, "utf8"));
    assert.equal(saved.workEnd, "19:00");
    assert.equal(saved.showInBar, false);
  } finally {
    if (host) await host.stop();
  }
});
