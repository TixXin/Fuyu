import type { TokenCounts, TokenHistoryDay } from "./token-history/api";

export type TokenHistoryRange = "1D" | "1W" | "1M" | "1Y";
export type TokenHistorySource = "claude" | "codex";

export const TOKEN_HISTORY_RANGES: readonly TokenHistoryRange[] = ["1D", "1W", "1M", "1Y"];

export const EMPTY_TOKEN_COUNTS: TokenCounts = {
  input: 0,
  output: 0,
  cacheWrite: 0,
  cacheRead: 0,
};

export type TokenOverviewTotals = {
  day: number;
  week: number;
  month: number;
  year: number;
};

export type SourceShareSlice = {
  source: TokenHistorySource;
  total: number;
  share: number;
  percent: number;
};

export type SourceShareSummary = {
  total: number;
  slices: SourceShareSlice[];
};

export type HeatmapLevel = 0 | 1 | 2 | 3 | 4;

export type HeatmapCell = {
  date: string;
  total: number;
  level: HeatmapLevel;
  claude: TokenCounts;
  codex: TokenCounts;
  future: boolean;
};

export type HeatmapMonthLabel = {
  column: number;
  month: number;
};

export type HeatmapGrid = {
  weeks: number;
  columns: HeatmapCell[][];
  monthLabels: HeatmapMonthLabel[];
  maxTotal: number;
};

function safeCount(value: number): number {
  return Number.isFinite(value) && value > 0 ? value : 0;
}

export function sumTokenCounts(counts: TokenCounts | null | undefined): number {
  if (!counts) return 0;
  return (
    safeCount(counts.input) +
    safeCount(counts.output) +
    safeCount(counts.cacheWrite) +
    safeCount(counts.cacheRead)
  );
}

export function addTokenCounts(a: TokenCounts, b: TokenCounts): TokenCounts {
  return {
    input: safeCount(a.input) + safeCount(b.input),
    output: safeCount(a.output) + safeCount(b.output),
    cacheWrite: safeCount(a.cacheWrite) + safeCount(b.cacheWrite),
    cacheRead: safeCount(a.cacheRead) + safeCount(b.cacheRead),
  };
}

export function dayTotalTokens(day: TokenHistoryDay): number {
  return sumTokenCounts(day.claude) + sumTokenCounts(day.codex);
}

function formatScaled(value: number, unit: string): string {
  const rounded = Math.round((value + Number.EPSILON) * 10) / 10;
  const fixed = rounded.toFixed(1);
  return `${fixed.endsWith(".0") ? fixed.slice(0, -2) : fixed}${unit}`;
}

export function formatCompactTokens(count: number): string {
  const safe = safeCount(count);
  if (safe === 0) return "0";
  if (safe < 1_000) return String(Math.round(safe));
  if (safe < 1_000_000) {
    const k = safe / 1_000;
    if (k >= 999.95) return "1M";
    return formatScaled(k, "K");
  }
  if (safe < 1_000_000_000) {
    const m = safe / 1_000_000;
    if (m >= 999.95) return "1B";
    return formatScaled(m, "M");
  }
  return formatScaled(safe / 1_000_000_000, "B");
}

function pad2(value: number): string {
  return value < 10 ? `0${value}` : String(value);
}

export function localDateKey(timestampMs: number): string {
  const date = new Date(timestampMs);
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

export function parseDateKey(key: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(key);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const date = new Date(year, month - 1, day);
  if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day) {
    return null;
  }
  return date;
}

export function shiftDateKey(key: string, deltaDays: number): string {
  const parsed = parseDateKey(key);
  if (!parsed) return key;
  parsed.setDate(parsed.getDate() + deltaDays);
  return `${parsed.getFullYear()}-${pad2(parsed.getMonth() + 1)}-${pad2(parsed.getDate())}`;
}

export function rangeDays(range: TokenHistoryRange): number {
  switch (range) {
    case "1D":
      return 1;
    case "1W":
      return 7;
    case "1M":
      return 30;
    case "1Y":
      return 365;
  }
}

export function computeTokenOverview(
  days: readonly TokenHistoryDay[],
  todayKey: string,
): TokenOverviewTotals {
  const startWeek = shiftDateKey(todayKey, -6);
  const startMonth = shiftDateKey(todayKey, -29);
  const startYear = shiftDateKey(todayKey, -364);
  let day = 0;
  let week = 0;
  let month = 0;
  let year = 0;

  for (const entry of days) {
    if (entry.date > todayKey || entry.date < startYear) continue;
    const total = dayTotalTokens(entry);
    if (total <= 0) continue;
    year += total;
    if (entry.date >= startMonth) month += total;
    if (entry.date >= startWeek) week += total;
    if (entry.date === todayKey) day += total;
  }

  return { day, week, month, year };
}

export function computeSourceShare(
  days: readonly TokenHistoryDay[],
  todayKey: string,
  range: TokenHistoryRange,
): SourceShareSummary {
  const startKey = shiftDateKey(todayKey, -(rangeDays(range) - 1));
  let claude = 0;
  let codex = 0;

  for (const entry of days) {
    if (entry.date > todayKey || entry.date < startKey) continue;
    claude += sumTokenCounts(entry.claude);
    codex += sumTokenCounts(entry.codex);
  }

  const total = claude + codex;
  if (total <= 0) return { total: 0, slices: [] };

  const raw: { source: TokenHistorySource; total: number; exact: number }[] = [];
  if (claude > 0) raw.push({ source: "claude", total: claude, exact: (claude / total) * 100 });
  if (codex > 0) raw.push({ source: "codex", total: codex, exact: (codex / total) * 100 });
  raw.sort((a, b) => b.total - a.total || (a.source === "claude" ? -1 : 1));

  if (raw.length === 1) {
    return {
      total,
      slices: [{ source: raw[0].source, total: raw[0].total, share: 1, percent: 100 }],
    };
  }

  let first = Math.round(raw[0].exact);
  if (first >= 100) first = 99;
  if (first <= 0) first = 1;
  const second = 100 - first;

  return {
    total,
    slices: [
      { source: raw[0].source, total: raw[0].total, share: raw[0].total / total, percent: first },
      { source: raw[1].source, total: raw[1].total, share: raw[1].total / total, percent: second },
    ],
  };
}

function quantile(sorted: readonly number[], ratio: number): number {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.floor((sorted.length - 1) * ratio)));
  return sorted[idx];
}

export function heatmapLevel(total: number, sortedNonZero: readonly number[]): HeatmapLevel {
  if (total <= 0 || sortedNonZero.length === 0) return 0;
  const max = sortedNonZero[sortedNonZero.length - 1];
  if (sortedNonZero.length < 4 || max === sortedNonZero[0]) {
    if (total >= max * 0.75) return 4;
    if (total >= max * 0.5) return 3;
    if (total >= max * 0.25) return 2;
    return 1;
  }
  const q1 = quantile(sortedNonZero, 0.25);
  const q2 = quantile(sortedNonZero, 0.5);
  const q3 = quantile(sortedNonZero, 0.75);
  if (total > q3) return 4;
  if (total > q2) return 3;
  if (total > q1) return 2;
  return 1;
}

export function visibleHeatmapWeeks(
  containerWidth: number,
  maxWeeks = 53,
  minWeeks = 14,
): number {
  if (!Number.isFinite(containerWidth) || containerWidth <= 0) return maxWeeks;
  const fit = Math.floor((containerWidth + 3) / 10);
  return Math.max(minWeeks, Math.min(maxWeeks, fit));
}

export function buildHeatmapGrid(
  days: readonly TokenHistoryDay[],
  todayKey: string,
  weeks = 53,
): HeatmapGrid {
  const safeWeeks = Math.max(1, Math.min(53, Math.floor(weeks)));
  const todayDate = parseDateKey(todayKey) ?? new Date();
  const todayDow = todayDate.getDay();
  const thisWeekSunday = shiftDateKey(todayKey, -todayDow);
  const startKey = shiftDateKey(thisWeekSunday, -(safeWeeks - 1) * 7);

  const byDate = new Map<string, TokenHistoryDay>();
  for (const entry of days) {
    byDate.set(entry.date, entry);
  }

  const nonZero: number[] = [];
  const rawColumns: { date: string; day: TokenHistoryDay | undefined; total: number; future: boolean }[][] = [];

  for (let col = 0; col < safeWeeks; col += 1) {
    const column: { date: string; day: TokenHistoryDay | undefined; total: number; future: boolean }[] = [];
    for (let row = 0; row < 7; row += 1) {
      const date = shiftDateKey(startKey, col * 7 + row);
      const future = date > todayKey;
      const day = future ? undefined : byDate.get(date);
      const total = day ? dayTotalTokens(day) : 0;
      if (total > 0) nonZero.push(total);
      column.push({ date, day, total, future });
    }
    rawColumns.push(column);
  }

  nonZero.sort((a, b) => a - b);
  const maxTotal = nonZero.length > 0 ? nonZero[nonZero.length - 1] : 0;

  const columns: HeatmapCell[][] = rawColumns.map((column) =>
    column.map(({ date, day, total, future }) => ({
      date,
      total,
      level: future ? 0 : heatmapLevel(total, nonZero),
      claude: day?.claude ?? EMPTY_TOKEN_COUNTS,
      codex: day?.codex ?? EMPTY_TOKEN_COUNTS,
      future,
    })),
  );

  const monthLabels: HeatmapMonthLabel[] = [];
  let prevMonth = -1;
  for (let col = 0; col < columns.length; col += 1) {
    const representative = columns[col].find((cell) => !cell.future);
    if (!representative) continue;
    const parsed = parseDateKey(representative.date);
    if (!parsed) continue;
    const month = parsed.getMonth();
    if (month !== prevMonth) {
      const last = monthLabels[monthLabels.length - 1];
      if (!last || col - last.column >= 3) {
        monthLabels.push({ column: col, month });
      } else if (monthLabels.length === 1) {
        monthLabels[0] = { column: col, month };
      }
      prevMonth = month;
    }
  }

  return { weeks: safeWeeks, columns, monthLabels, maxTotal };
}
