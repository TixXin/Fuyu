export const CLOCK_PREFS_KEY = "fuyu-clock-prefs";
export const CLOCK_PREFS_EVENT = "fuyu-clock-prefs-changed";

export type ClockFormat = "system" | "24h" | "12h";
export type ClockDateMode = "none" | "short" | "weekday" | "dateWeekday";
export type ClockClickAction = "calendar" | "none";
export type ClockPeriodSize = "same" | "medium" | "small";

export type ClockPrefs = {
  format: ClockFormat;
  showSeconds: boolean;
  dateMode: ClockDateMode;
  clickAction: ClockClickAction;
  periodSize: ClockPeriodSize;
};

export const CLOCK_FORMATS = ["system", "24h", "12h"] as const satisfies readonly ClockFormat[];
export const CLOCK_DATE_MODES = ["none", "short", "weekday", "dateWeekday"] as const satisfies readonly ClockDateMode[];
export const CLOCK_CLICK_ACTIONS = ["calendar", "none"] as const satisfies readonly ClockClickAction[];
export const CLOCK_PERIOD_SIZES = ["same", "medium", "small"] as const satisfies readonly ClockPeriodSize[];

export const DEFAULT_CLOCK_PREFS: ClockPrefs = {
  format: "24h",
  showSeconds: false,
  dateMode: "none",
  clickAction: "calendar",
  periodSize: "same",
};

export function normalizeClockPrefs(value: unknown): ClockPrefs {
  const saved = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const format = (CLOCK_FORMATS as readonly unknown[]).includes(saved.format) ? (saved.format as ClockFormat) : DEFAULT_CLOCK_PREFS.format;
  const dateMode = (CLOCK_DATE_MODES as readonly unknown[]).includes(saved.dateMode) ? (saved.dateMode as ClockDateMode) : DEFAULT_CLOCK_PREFS.dateMode;
  const clickAction = (CLOCK_CLICK_ACTIONS as readonly unknown[]).includes(saved.clickAction) ? (saved.clickAction as ClockClickAction) : DEFAULT_CLOCK_PREFS.clickAction;
  const periodSize = (CLOCK_PERIOD_SIZES as readonly unknown[]).includes(saved.periodSize) ? (saved.periodSize as ClockPeriodSize) : DEFAULT_CLOCK_PREFS.periodSize;
  return {
    format,
    showSeconds: saved.showSeconds === true,
    dateMode,
    clickAction,
    periodSize,
  };
}

export function msUntilNextTick(nowMs: number, showSeconds: boolean): number {
  const step = showSeconds ? 1_000 : 60_000;
  const rem = step - (nowMs % step);
  return rem < 50 ? rem + step : rem;
}

export type ClockTimeParts = { period: string; digits: string; periodFirst: boolean };

export function formatClockChip(now: Date, prefs: ClockPrefs, locale: string): { date: string; time: string; full: string; parts: ClockTimeParts } {
  const lang = locale.toLowerCase().startsWith("zh") ? "zh-CN" : "en-US";
  const hour12 = prefs.format === "12h" ? true : prefs.format === "24h" ? false : undefined;
  const formatter = new Intl.DateTimeFormat(lang, {
    hour: "2-digit",
    minute: "2-digit",
    ...(prefs.showSeconds ? { second: "2-digit" } : {}),
    ...(hour12 !== undefined ? { hour12 } : {}),
  });
  const time = formatter.format(now);
  const pieces = formatter.formatToParts(now);
  const periodAt = pieces.findIndex((piece) => piece.type === "dayPeriod");
  const parts: ClockTimeParts = periodAt < 0
    ? { period: "", digits: time, periodFirst: false }
    : {
      period: pieces[periodAt].value,
      digits: pieces.filter((_, index) => index !== periodAt).map((piece) => piece.value).join("").trim(),
      periodFirst: pieces.slice(0, periodAt).every((piece) => piece.type === "literal"),
    };
  let date = "";
  if (prefs.dateMode === "short") {
    date = `${String(now.getMonth() + 1).padStart(2, "0")}/${String(now.getDate()).padStart(2, "0")}`;
  } else if (prefs.dateMode === "weekday") {
    date = new Intl.DateTimeFormat(lang, { weekday: "short" }).format(now);
  } else if (prefs.dateMode === "dateWeekday") {
    const md = `${String(now.getMonth() + 1).padStart(2, "0")}/${String(now.getDate()).padStart(2, "0")}`;
    const wd = new Intl.DateTimeFormat(lang, { weekday: "short" }).format(now);
    date = `${md} ${wd}`;
  }
  const full = date ? `${date} ${time}` : time;
  return { date, time, full, parts };
}
