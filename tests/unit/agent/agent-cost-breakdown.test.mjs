import assert from "node:assert/strict";
import test from "node:test";
import {
  formatShare,
  overviewCostRows,
  rankedCostRows,
} from "../../../src/desktop/ui/features/agent-status/costBreakdown.ts";

const DAY = 24 * 60 * 60 * 1000;
const totals = (today, week, fiveHour = 0) => ({
  fiveHour,
  blockStart: null,
  blockEnd: null,
  today,
  week,
  unpriced: [],
});
const makeCost = (claude, codex, breakdown) => ({
  claude,
  codex,
  breakdown,
  dayStart: 10 * DAY,
  weekStart: 7 * DAY,
  readAt: 10 * DAY + 1000,
  pricesUpdatedAt: null,
});

const opts = {
  noProjectLabel: "No project",
  otherLabel: (count) => `${count} more`,
};

test("overviewCostRows ranks Claude and Codex for day and week and drops zero providers", () => {
  const cost = makeCost(totals(12, 40), totals(0, 60));
  const day = overviewCostRows(cost, "day", { claude: "Claude Code", codex: "Codex" });
  assert.equal(day.total, 12);
  assert.deepEqual(
    day.rows.map((row) => [row.key, row.amount, formatShare(row.share)]),
    [["claude", 12, "100%"]],
  );

  const week = overviewCostRows(cost, "week", { claude: "Claude Code", codex: "Codex" });
  assert.equal(week.total, 100);
  assert.deepEqual(
    week.rows.map((row) => [row.key, row.amount, formatShare(row.share)]),
    [
      ["codex", 60, "60%"],
      ["claude", 40, "40%"],
    ],
  );
});

test("rankedCostRows sorts by selected period, maps empty label to fallback, and folds overflow into other", () => {
  const items = [
    { key: "e:/a", label: "alpha", path: "E:/a", today: 2, week: 30 },
    { key: "e:/b", label: "beta", path: "E:/b", today: 8, week: 10 },
    { key: "", label: "", path: null, today: 0, week: 5 },
    { key: "e:/c", label: "gamma", path: "E:/c", today: 1, week: 4 },
    { key: "e:/d", label: "delta", path: "E:/d", today: 0.05, week: 1 },
  ];

  const day = rankedCostRows(items, "day", { ...opts, limit: 2 });
  assert.equal(day.rows.length, 3);
  assert.equal(day.rows[0].label, "beta");
  assert.equal(day.rows[1].label, "alpha");
  assert.equal(day.rows[2].isOther, true);
  assert.equal(day.rows[2].label, "2 more");
  assert.equal(day.rows[2].otherCount, 2);

  const week = rankedCostRows(items, "week", { ...opts, limit: 10 });
  assert.equal(week.rows[0].label, "alpha");
  assert.equal(week.rows[2].label, "No project");
  assert.equal(week.rows[2].key, "__none__");
  assert.equal(formatShare(0.004), "<1%");
  assert.equal(formatShare(0), "0%");
});

test("rankedCostRows and overviewCostRows return empty when breakdown is missing or period has zero spend", () => {
  assert.deepEqual(rankedCostRows(undefined, "day", opts), { total: 0, rows: [] });
  assert.deepEqual(
    rankedCostRows([{ key: "e:/a", label: "alpha", today: 0, week: 5 }], "day", opts),
    { total: 0, rows: [] },
  );
  assert.deepEqual(overviewCostRows(null, "week", { claude: "Claude Code", codex: "Codex" }), {
    total: 0,
    rows: [],
  });
});
