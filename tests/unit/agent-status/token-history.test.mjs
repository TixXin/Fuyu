import assert from "node:assert/strict";
import test from "node:test";
import {
  buildHeatmapGrid,
  computeSourceShare,
  computeTokenOverview,
  EMPTY_TOKEN_COUNTS,
  formatCompactTokens,
  heatmapLevel,
  shiftDateKey,
  visibleHeatmapWeeks,
} from "../../../src/desktop/ui/features/agent-status/tokenHistory.ts";

const counts = (input, output = 0, cacheWrite = 0, cacheRead = 0) => ({
  input,
  output,
  cacheWrite,
  cacheRead,
});

const day = (date, claude = EMPTY_TOKEN_COUNTS, codex = EMPTY_TOKEN_COUNTS) => ({
  date,
  claude,
  codex,
});

test("formatCompactTokens uses K/M/B with clean rounding and unit rollover", () => {
  assert.equal(formatCompactTokens(0), "0");
  assert.equal(formatCompactTokens(-5), "0");
  assert.equal(formatCompactTokens(Number.NaN), "0");
  assert.equal(formatCompactTokens(420), "420");
  assert.equal(formatCompactTokens(1_000), "1K");
  assert.equal(formatCompactTokens(12_450), "12.5K");
  assert.equal(formatCompactTokens(999_990), "1M");
  assert.equal(formatCompactTokens(26_200_000), "26.2M");
  assert.equal(formatCompactTokens(807_700_000), "807.7M");
  assert.equal(formatCompactTokens(999_960_000), "1B");
  assert.equal(formatCompactTokens(5_400_000_000), "5.4B");
});

test("computeTokenOverview sums 1D/1W/1M/1Y inclusive windows and ignores future or older days", () => {
  const today = "2026-12-20";
  const days = [
    day(shiftDateKey(today, 1), counts(9_000)),
    day(today, counts(100, 50, 25, 25), counts(300)),
    day(shiftDateKey(today, -6), counts(1_000)),
    day(shiftDateKey(today, -7), counts(2_000)),
    day(shiftDateKey(today, -29), counts(4_000)),
    day(shiftDateKey(today, -30), counts(8_000)),
    day(shiftDateKey(today, -364), counts(16_000)),
    day(shiftDateKey(today, -365), counts(32_000)),
  ];

  assert.deepEqual(computeTokenOverview(days, today), {
    day: 500,
    week: 1_500,
    month: 7_500,
    year: 31_500,
  });
});

test("computeSourceShare ranks active sources, keeps percentages summing to 100, and drops empty sources", () => {
  const today = "2026-12-20";
  const days = [
    day(today, counts(720), counts(280)),
    day(shiftDateKey(today, -5), counts(0), counts(1_000)),
    day(shiftDateKey(today, -20), counts(10_000), counts(5)),
  ];

  const oneDay = computeSourceShare(days, today, "1D");
  assert.equal(oneDay.total, 1_000);
  assert.deepEqual(
    oneDay.slices.map((slice) => [slice.source, slice.percent]),
    [["claude", 72], ["codex", 28]],
  );

  const oneWeek = computeSourceShare(days, today, "1W");
  assert.equal(oneWeek.total, 2_000);
  assert.deepEqual(
    oneWeek.slices.map((slice) => [slice.source, slice.percent]),
    [["codex", 64], ["claude", 36]],
  );

  const skewed = computeSourceShare([day(today, counts(10_000), counts(5))], today, "1D");
  assert.deepEqual(
    skewed.slices.map((slice) => [slice.source, slice.percent]),
    [["claude", 99], ["codex", 1]],
  );

  const single = computeSourceShare([day(today, counts(500), EMPTY_TOKEN_COUNTS)], today, "1D");
  assert.deepEqual(
    single.slices.map((slice) => [slice.source, slice.percent]),
    [["claude", 100]],
  );

  assert.deepEqual(computeSourceShare([], today, "1M"), { total: 0, slices: [] });
});

test("buildHeatmapGrid lays out 53 weeks, marks future cells, assigns 5 levels, and avoids crowded month labels", () => {
  const today = "2026-12-20";
  const days = [
    day(today, counts(1_000)),
    day(shiftDateKey(today, -1), counts(4_000)),
    day(shiftDateKey(today, -2), counts(10_000)),
    day(shiftDateKey(today, -3), counts(25_000)),
    day(shiftDateKey(today, -4), counts(60_000)),
  ];

  const grid = buildHeatmapGrid(days, today, 53);
  assert.equal(grid.weeks, 53);
  assert.equal(grid.columns.length, 53);
  assert.ok(grid.columns.every((col) => col.length === 7));

  const lastCol = grid.columns[52];
  assert.equal(lastCol[0].date, today);
  assert.equal(lastCol[0].future, false);
  assert.equal(lastCol[1].future, true);

  const levels = new Set(grid.columns.flat().filter((cell) => !cell.future).map((cell) => cell.level));
  assert.deepEqual([...levels].sort(), [0, 1, 2, 3, 4]);

  assert.ok(grid.monthLabels.length >= 10);
  for (let i = 1; i < grid.monthLabels.length; i += 1) {
    assert.ok(grid.monthLabels[i].column - grid.monthLabels[i - 1].column >= 3);
  }

  assert.equal(heatmapLevel(0, [10, 20, 30, 40]), 0);
  assert.equal(visibleHeatmapWeeks(0), 53);
  assert.equal(visibleHeatmapWeeks(600), 53);
  assert.equal(visibleHeatmapWeeks(300), 30);
  assert.equal(visibleHeatmapWeeks(80), 14);
});

test("a leading month stub gives way to the next month, so January is labelled across the new year", () => {
  const grid = buildHeatmapGrid([], "2026-12-20", 53);
  assert.equal(grid.columns[0][0].date, "2025-12-21");
  assert.deepEqual(grid.monthLabels[0], { column: 2, month: 0 });
  assert.ok(!grid.monthLabels.some((label) => label.month === 11 && label.column < 3));
  for (let i = 1; i < grid.monthLabels.length; i += 1) {
    assert.ok(grid.monthLabels[i].column - grid.monthLabels[i - 1].column >= 3);
  }

  const midYear = buildHeatmapGrid([], "2026-06-17", 53);
  assert.equal(midYear.monthLabels[0].column, 0);
  assert.equal(midYear.monthLabels[0].month, 5);
});
