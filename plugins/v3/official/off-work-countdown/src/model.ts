export type RestMode = "double" | "single" | "alternate";
export type PaydayAdjust = "before" | "after" | "none";
export type BarStyle = "compact" | "label" | "icon";
export type CurrencySymbol = "¥" | "$" | "€" | "£";
export type HolidaySyncStatus = "idle" | "loading" | "ready" | "error";

export interface HolidayDay {
  date: string;
  name: string;
  isOffDay: boolean;
}

export interface HolidayYearData {
  year: number;
  days: HolidayDay[];
  source: string;
  fetchedAt: number;
}

export interface OffWorkSettings {
  workStart: string;
  workEnd: string;
  lunchEnabled: boolean;
  lunchStart: string;
  lunchEnd: string;
  showLunchCountdown: boolean;
  restMode: RestMode;
  bigWeekAnchor: string;
  useHolidays: boolean;
  paydayEnabled: boolean;
  paydayDay: number;
  paydayAdjust: PaydayAdjust;
  showEarnings: boolean;
  monthlySalary: number;
  currencySymbol: CurrencySymbol;
  showInBar: boolean;
  offWorkBubble: boolean;
  barStyle: BarStyle;
  showSeconds: boolean;
}

export interface HolidaySyncState {
  status: HolidaySyncStatus;
  years: number[];
  source: string | null;
  updatedAt: number | null;
  error: string | null;
}

export interface OffWorkSnapshot {
  settings: OffWorkSettings;
  holidays: Record<string, HolidayDay>;
  holidaySync: HolidaySyncState;
  at: number;
}

export const METHODS = {
  snapshot: "off-work:get",
  setSettings: "off-work:setSettings",
  refreshHolidays: "off-work:refreshHolidays",
} as const;

export const TOPICS = {
  snapshot: "off-work:snapshot",
} as const;

export const DEFAULT_SETTINGS: OffWorkSettings = {
  workStart: "09:00",
  workEnd: "18:00",
  lunchEnabled: true,
  lunchStart: "12:00",
  lunchEnd: "13:30",
  showLunchCountdown: true,
  restMode: "double",
  bigWeekAnchor: "2026-01-05",
  useHolidays: true,
  paydayEnabled: true,
  paydayDay: 15,
  paydayAdjust: "before",
  showEarnings: false,
  monthlySalary: 10000,
  currencySymbol: "¥",
  showInBar: true,
  offWorkBubble: false,
  barStyle: "compact",
  showSeconds: false,
};

export const CURRENCY_SYMBOLS: readonly CurrencySymbol[] = ["¥", "$", "€", "£"];

const CLOCK_RE = /^([01]\d|2[0-3]):([0-5]\d)$/;
const DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

export function parseClockMinutes(clock: string): number | null {
  const match = CLOCK_RE.exec(clock.trim());
  if (!match) return null;
  return Number(match[1]) * 60 + Number(match[2]);
}

function cleanClock(value: unknown, fallback: string): string {
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  return CLOCK_RE.test(trimmed) ? trimmed : fallback;
}

function cleanDate(value: unknown, fallback: string): string {
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  const match = DATE_RE.exec(trimmed);
  if (!match) return fallback;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const check = new Date(year, month - 1, day);
  if (check.getFullYear() !== year || check.getMonth() !== month - 1 || check.getDate() !== day) return fallback;
  return trimmed;
}

function cleanRestMode(value: unknown, fallback: RestMode): RestMode {
  return value === "double" || value === "single" || value === "alternate" ? value : fallback;
}

function cleanPaydayAdjust(value: unknown, fallback: PaydayAdjust): PaydayAdjust {
  return value === "before" || value === "after" || value === "none" ? value : fallback;
}

function cleanBarStyle(value: unknown, fallback: BarStyle): BarStyle {
  return value === "compact" || value === "label" || value === "icon" ? value : fallback;
}

function cleanCurrency(value: unknown, fallback: CurrencySymbol): CurrencySymbol {
  return value === "¥" || value === "$" || value === "€" || value === "£" ? value : fallback;
}

function cleanPayday(value: unknown, fallback: number): number {
  const n = typeof value === "number" ? Math.round(value) : Number.NaN;
  if (!Number.isFinite(n)) return fallback;
  return Math.min(31, Math.max(1, n));
}

function cleanSalary(value: unknown, fallback: number): number {
  const n = typeof value === "number" ? value : Number.NaN;
  if (!Number.isFinite(n) || n < 0) return fallback;
  return Math.min(10_000_000, Math.round(n * 100) / 100);
}

export function normalizeSettings(raw: unknown, base: OffWorkSettings = DEFAULT_SETTINGS): OffWorkSettings {
  const data = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  let workStart = cleanClock(data.workStart, base.workStart);
  let workEnd = cleanClock(data.workEnd, base.workEnd);
  const startMin = parseClockMinutes(workStart) ?? 540;
  const endMin = parseClockMinutes(workEnd) ?? 1080;
  if (endMin <= startMin) {
    workStart = base.workStart;
    workEnd = base.workEnd;
  }
  const finalStart = parseClockMinutes(workStart) ?? 540;
  const finalEnd = parseClockMinutes(workEnd) ?? 1080;
  let lunchStart = cleanClock(data.lunchStart, base.lunchStart);
  let lunchEnd = cleanClock(data.lunchEnd, base.lunchEnd);
  const lunchStartMin = parseClockMinutes(lunchStart) ?? 720;
  const lunchEndMin = parseClockMinutes(lunchEnd) ?? 810;
  if (lunchStartMin <= finalStart || lunchEndMin >= finalEnd || lunchEndMin <= lunchStartMin) {
    lunchStart = base.lunchStart;
    lunchEnd = base.lunchEnd;
  }
  return {
    workStart,
    workEnd,
    lunchEnabled: typeof data.lunchEnabled === "boolean" ? data.lunchEnabled : base.lunchEnabled,
    lunchStart,
    lunchEnd,
    showLunchCountdown: typeof data.showLunchCountdown === "boolean" ? data.showLunchCountdown : base.showLunchCountdown,
    restMode: cleanRestMode(data.restMode, base.restMode),
    bigWeekAnchor: cleanDate(data.bigWeekAnchor, base.bigWeekAnchor),
    useHolidays: typeof data.useHolidays === "boolean" ? data.useHolidays : base.useHolidays,
    paydayEnabled: typeof data.paydayEnabled === "boolean" ? data.paydayEnabled : base.paydayEnabled,
    paydayDay: cleanPayday(data.paydayDay, base.paydayDay),
    paydayAdjust: cleanPaydayAdjust(data.paydayAdjust, base.paydayAdjust),
    showEarnings: typeof data.showEarnings === "boolean" ? data.showEarnings : base.showEarnings,
    monthlySalary: cleanSalary(data.monthlySalary, base.monthlySalary),
    currencySymbol: cleanCurrency(data.currencySymbol, base.currencySymbol),
    showInBar: typeof data.showInBar === "boolean" ? data.showInBar : base.showInBar,
    offWorkBubble: typeof data.offWorkBubble === "boolean" ? data.offWorkBubble : base.offWorkBubble,
    barStyle: cleanBarStyle(data.barStyle, base.barStyle),
    showSeconds: typeof data.showSeconds === "boolean" ? data.showSeconds : base.showSeconds,
  };
}
