import { parseClockMinutes, type HolidayDay, type OffWorkSettings } from "./model.ts";

export type OffWorkPhase = "to-lunch" | "to-off-work" | "after-work" | "rest-day";

export interface PaydayInfo {
  date: string;
  daysLeft: number;
  isToday: boolean;
  adjusted: boolean;
}

export interface EarningsInfo {
  earned: number;
  dailyRate: number;
  workdaysInMonth: number;
}

export interface OffWorkEvaluation {
  phase: OffWorkPhase;
  todayKey: string;
  todayWorkday: boolean;
  isBigWeek: boolean;
  inLunch: boolean;
  beforeWork: boolean;
  holidayName: string | null;
  makeupWorkdayName: string | null;
  targetAt: number;
  remainingMs: number;
  offWorkRemainingMs: number | null;
  restDaysRemaining: number;
  workProgress: number;
  payday: PaydayInfo | null;
  earnings: EarningsInfo | null;
}

interface Ymd {
  year: number;
  month: number;
  day: number;
}

const DAY_MS = 86_400_000;
const MAX_LOOKAHEAD_DAYS = 60;

export function formatDateKey(year: number, month: number, day: number): string {
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export function parseDateKey(key: string): Ymd | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(key.trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const check = new Date(year, month - 1, day);
  if (check.getFullYear() !== year || check.getMonth() !== month - 1 || check.getDate() !== day) return null;
  return { year, month, day };
}

function toDayNumber(year: number, month: number, day: number): number {
  return Math.floor(Date.UTC(year, month - 1, day) / DAY_MS);
}

function fromDayNumber(dayNum: number): Ymd {
  const dt = new Date(dayNum * DAY_MS);
  return { year: dt.getUTCFullYear(), month: dt.getUTCMonth() + 1, day: dt.getUTCDate() };
}

function weekdayOf(year: number, month: number, day: number): number {
  return new Date(Date.UTC(year, month - 1, day)).getUTCDay();
}

function daysInMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function localTimestamp(ymd: Ymd, minutes: number): number {
  return new Date(ymd.year, ymd.month - 1, ymd.day, Math.floor(minutes / 60), minutes % 60, 0, 0).getTime();
}

export function isBigWeekDate(year: number, month: number, day: number, anchorKey: string): boolean {
  const anchor = parseDateKey(anchorKey) ?? { year: 2026, month: 1, day: 5 };
  const anchorMonday = toDayNumber(anchor.year, anchor.month, anchor.day) - ((weekdayOf(anchor.year, anchor.month, anchor.day) + 6) % 7);
  const targetMonday = toDayNumber(year, month, day) - ((weekdayOf(year, month, day) + 6) % 7);
  const weekDiff = Math.round((targetMonday - anchorMonday) / 7);
  return ((weekDiff % 2) + 2) % 2 === 0;
}

export function isWorkdayDate(
  year: number,
  month: number,
  day: number,
  settings: Pick<OffWorkSettings, "restMode" | "bigWeekAnchor" | "useHolidays">,
  holidays: Readonly<Record<string, HolidayDay>> = {},
): boolean {
  const key = formatDateKey(year, month, day);
  if (settings.useHolidays && Object.hasOwn(holidays, key)) {
    return !holidays[key].isOffDay;
  }
  const dow = weekdayOf(year, month, day);
  if (dow === 0) return false;
  if (dow === 6) {
    if (settings.restMode === "double") return false;
    if (settings.restMode === "single") return true;
    return !isBigWeekDate(year, month, day, settings.bigWeekAnchor);
  }
  return true;
}

function findNextWorkday(
  startDayNum: number,
  settings: Pick<OffWorkSettings, "restMode" | "bigWeekAnchor" | "useHolidays">,
  holidays: Readonly<Record<string, HolidayDay>>,
): number {
  for (let offset = 0; offset < MAX_LOOKAHEAD_DAYS; offset += 1) {
    const candidate = fromDayNumber(startDayNum + offset);
    if (isWorkdayDate(candidate.year, candidate.month, candidate.day, settings, holidays)) {
      return startDayNum + offset;
    }
  }
  return startDayNum;
}

export function countWorkdaysInMonth(
  year: number,
  month: number,
  settings: Pick<OffWorkSettings, "restMode" | "bigWeekAnchor" | "useHolidays">,
  holidays: Readonly<Record<string, HolidayDay>> = {},
): number {
  const total = daysInMonth(year, month);
  let count = 0;
  for (let day = 1; day <= total; day += 1) {
    if (isWorkdayDate(year, month, day, settings, holidays)) count += 1;
  }
  return count;
}

function resolvePaydayForMonth(
  year: number,
  month: number,
  settings: Pick<OffWorkSettings, "paydayDay" | "paydayAdjust" | "restMode" | "bigWeekAnchor" | "useHolidays">,
  holidays: Readonly<Record<string, HolidayDay>>,
): { dayNum: number; date: string; adjusted: boolean } {
  const rawDay = Math.min(Math.max(1, Math.round(settings.paydayDay)), daysInMonth(year, month));
  const rawDayNum = toDayNumber(year, month, rawDay);
  if (settings.paydayAdjust === "none") {
    return { dayNum: rawDayNum, date: formatDateKey(year, month, rawDay), adjusted: false };
  }
  const step = settings.paydayAdjust === "before" ? -1 : 1;
  let cursor = rawDayNum;
  for (let i = 0; i < 20; i += 1) {
    const ymd = fromDayNumber(cursor);
    if (isWorkdayDate(ymd.year, ymd.month, ymd.day, settings, holidays)) {
      return { dayNum: cursor, date: formatDateKey(ymd.year, ymd.month, ymd.day), adjusted: cursor !== rawDayNum };
    }
    cursor += step;
  }
  const fallback = fromDayNumber(rawDayNum);
  return { dayNum: rawDayNum, date: formatDateKey(fallback.year, fallback.month, fallback.day), adjusted: false };
}

export function computeNextPayday(
  at: number,
  settings: Pick<OffWorkSettings, "paydayEnabled" | "paydayDay" | "paydayAdjust" | "restMode" | "bigWeekAnchor" | "useHolidays">,
  holidays: Readonly<Record<string, HolidayDay>> = {},
): PaydayInfo | null {
  if (!settings.paydayEnabled) return null;
  const now = new Date(at);
  const year = now.getFullYear();
  const month = now.getMonth() + 1;
  const day = now.getDate();
  const todayNum = toDayNumber(year, month, day);
  const current = resolvePaydayForMonth(year, month, settings, holidays);
  const chosen =
    current.dayNum >= todayNum
      ? current
      : resolvePaydayForMonth(month === 12 ? year + 1 : year, month === 12 ? 1 : month + 1, settings, holidays);
  const daysLeft = Math.max(0, chosen.dayNum - todayNum);
  return { date: chosen.date, daysLeft, isToday: daysLeft === 0, adjusted: chosen.adjusted };
}

function computeWorkProgress(
  at: number,
  startAt: number,
  endAt: number,
  validLunch: boolean,
  lunchStartAt: number,
  lunchEndAt: number,
): number {
  if (at <= startAt) return 0;
  if (at >= endAt) return 1;
  const lunchMs = validLunch ? Math.max(0, lunchEndAt - lunchStartAt) : 0;
  const totalWorkMs = Math.max(1, endAt - startAt - lunchMs);
  let workedMs = at - startAt;
  if (validLunch) {
    if (at >= lunchEndAt) workedMs -= lunchMs;
    else if (at > lunchStartAt) workedMs = lunchStartAt - startAt;
  }
  return Math.min(1, Math.max(0, workedMs / totalWorkMs));
}

export function evaluateOffWork(
  at: number,
  settings: OffWorkSettings,
  holidays: Readonly<Record<string, HolidayDay>> = {},
): OffWorkEvaluation {
  const now = new Date(at);
  const today: Ymd = { year: now.getFullYear(), month: now.getMonth() + 1, day: now.getDate() };
  const todayKey = formatDateKey(today.year, today.month, today.day);
  const todayNum = toDayNumber(today.year, today.month, today.day);
  const isBigWeek = isBigWeekDate(today.year, today.month, today.day, settings.bigWeekAnchor);
  const todayWorkday = isWorkdayDate(today.year, today.month, today.day, settings, holidays);
  const holidayEntry = settings.useHolidays && Object.hasOwn(holidays, todayKey) ? holidays[todayKey] : null;
  const holidayName = holidayEntry?.isOffDay ? holidayEntry.name : null;
  const makeupWorkdayName = holidayEntry && !holidayEntry.isOffDay ? holidayEntry.name : null;

  const workStartMin = parseClockMinutes(settings.workStart) ?? 540;
  const workEndMin = parseClockMinutes(settings.workEnd) ?? 1080;
  const lunchStartMin = parseClockMinutes(settings.lunchStart) ?? 720;
  const lunchEndMin = parseClockMinutes(settings.lunchEnd) ?? 810;
  const validLunch =
    settings.lunchEnabled &&
    lunchStartMin > workStartMin &&
    lunchEndMin < workEndMin &&
    lunchEndMin > lunchStartMin;

  const payday = computeNextPayday(at, settings, holidays);

  const buildEarnings = (progress: number): EarningsInfo | null => {
    if (!settings.showEarnings) return null;
    const workdaysInMonth = countWorkdaysInMonth(today.year, today.month, settings, holidays);
    const dailyRate = workdaysInMonth > 0 ? settings.monthlySalary / workdaysInMonth : 0;
    const earned = todayWorkday ? dailyRate * progress : 0;
    return { earned, dailyRate, workdaysInMonth };
  };

  if (!todayWorkday) {
    const nextWorkNum = findNextWorkday(todayNum + 1, settings, holidays);
    const nextWorkYmd = fromDayNumber(nextWorkNum);
    const targetAt = localTimestamp(nextWorkYmd, workStartMin);
    return {
      phase: "rest-day",
      todayKey,
      todayWorkday: false,
      isBigWeek,
      inLunch: false,
      beforeWork: false,
      holidayName,
      makeupWorkdayName: null,
      targetAt,
      remainingMs: Math.max(0, targetAt - at),
      offWorkRemainingMs: null,
      restDaysRemaining: Math.max(1, nextWorkNum - todayNum),
      workProgress: 1,
      payday,
      earnings: buildEarnings(0),
    };
  }

  const startAt = localTimestamp(today, workStartMin);
  const endAt = localTimestamp(today, workEndMin);
  const lunchStartAt = localTimestamp(today, lunchStartMin);
  const lunchEndAt = localTimestamp(today, lunchEndMin);

  if (at < startAt) {
    return {
      phase: "after-work",
      todayKey,
      todayWorkday: true,
      isBigWeek,
      inLunch: false,
      beforeWork: true,
      holidayName: null,
      makeupWorkdayName,
      targetAt: startAt,
      remainingMs: Math.max(0, startAt - at),
      offWorkRemainingMs: Math.max(0, endAt - at),
      restDaysRemaining: 0,
      workProgress: 0,
      payday,
      earnings: buildEarnings(0),
    };
  }

  if (at >= endAt) {
    const nextWorkNum = findNextWorkday(todayNum + 1, settings, holidays);
    const nextWorkYmd = fromDayNumber(nextWorkNum);
    const targetAt = localTimestamp(nextWorkYmd, workStartMin);
    return {
      phase: "after-work",
      todayKey,
      todayWorkday: true,
      isBigWeek,
      inLunch: false,
      beforeWork: false,
      holidayName: null,
      makeupWorkdayName,
      targetAt,
      remainingMs: Math.max(0, targetAt - at),
      offWorkRemainingMs: null,
      restDaysRemaining: Math.max(0, nextWorkNum - todayNum - 1),
      workProgress: 1,
      payday,
      earnings: buildEarnings(1),
    };
  }

  const workProgress = computeWorkProgress(at, startAt, endAt, validLunch, lunchStartAt, lunchEndAt);
  const offWorkRemainingMs = Math.max(0, endAt - at);

  if (validLunch && settings.showLunchCountdown && at < lunchStartAt) {
    return {
      phase: "to-lunch",
      todayKey,
      todayWorkday: true,
      isBigWeek,
      inLunch: false,
      beforeWork: false,
      holidayName: null,
      makeupWorkdayName,
      targetAt: lunchStartAt,
      remainingMs: Math.max(0, lunchStartAt - at),
      offWorkRemainingMs,
      restDaysRemaining: 0,
      workProgress,
      payday,
      earnings: buildEarnings(workProgress),
    };
  }

  const inLunch = validLunch && at >= lunchStartAt && at < lunchEndAt;
  return {
    phase: "to-off-work",
    todayKey,
    todayWorkday: true,
    isBigWeek,
    inLunch,
    beforeWork: false,
    holidayName: null,
    makeupWorkdayName,
    targetAt: endAt,
    remainingMs: offWorkRemainingMs,
    offWorkRemainingMs,
    restDaysRemaining: 0,
    workProgress,
    payday,
    earnings: buildEarnings(workProgress),
  };
}

export function formatDurationParts(ms: number): { days: number; hours: number; minutes: number; seconds: number } {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const days = Math.floor(totalSec / 86_400);
  const hours = Math.floor((totalSec % 86_400) / 3600);
  const minutes = Math.floor((totalSec % 3600) / 60);
  const seconds = totalSec % 60;
  return { days, hours, minutes, seconds };
}

export function formatHeroClock(ms: number, showSeconds: boolean, locale: "zh-CN" | "en"): string {
  const { days, hours, minutes, seconds } = formatDurationParts(ms);
  const hh = String(hours).padStart(2, "0");
  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");
  const clock = showSeconds ? `${hh}:${mm}:${ss}` : `${hh}:${mm}`;
  if (days > 0) return locale === "zh-CN" ? `${days}天 ${clock}` : `${days}d ${clock}`;
  return clock;
}

export function formatBarClock(ms: number, showSeconds: boolean, locale: "zh-CN" | "en"): string {
  const { days, hours, minutes, seconds } = formatDurationParts(ms);
  if (days > 0) {
    return locale === "zh-CN"
      ? hours > 0 ? `${days}天${hours}时` : `${days}天`
      : hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  }
  const hh = String(hours).padStart(2, "0");
  const mm = String(minutes).padStart(2, "0");
  if (showSeconds) return `${hh}:${mm}:${String(seconds).padStart(2, "0")}`;
  return `${hh}:${mm}`;
}

export function formatMoney(amount: number, symbol: string): string {
  return `${symbol}${amount.toFixed(2)}`;
}
