import assert from "node:assert/strict";
import test from "node:test";
import { normalizeBudget } from "../../../src/desktop/ui/lib/settings/agentSettings.ts";
import { emptyQuotaState, quotaAlertText, takeBudgetAlerts } from "../../../src/desktop/ui/features/agent-status/quotaAlerts.ts";
import { EMPTY_USAGES, usageLines, DEFAULT_USAGE_VIEW } from "../../../src/desktop/ui/features/agent-status/usage.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/agent.ts";

const DAY = 24 * 60 * 60 * 1000;
const totals = (today, week, fiveHour = 0) => ({ fiveHour, blockStart: null, blockEnd: null, today, week, unpriced: [] });
const cost = (claude, codex = totals(0, 0), dayStart = 10 * DAY) => ({ claude, codex, dayStart, weekStart: 7 * DAY, readAt: dayStart + 1000, pricesUpdatedAt: null });
const periods = (alerts) => alerts.map((alert) => `${alert.period}:${alert.spent}/${alert.budget}`);

test("a budget alerts once when Claude Code and Codex together pass it, not on every read", () => {
  const state = emptyQuotaState();
  const budgets = { day: 20, week: 100 };
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(12, 60)), budgets), []);
  assert.deepEqual(periods(takeBudgetAlerts(state, cost(totals(12, 60), totals(9, 9)), budgets)), ["day:21/20"]);
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(30, 70)), budgets), [], "still over the same day's budget");
  assert.deepEqual(periods(takeBudgetAlerts(state, cost(totals(30, 101)), budgets)), ["week:101/100"]);
  assert.deepEqual(periods(takeBudgetAlerts(state, cost(totals(25, 101), totals(0, 0), 11 * DAY), budgets)), ["day:25/20"], "a new day alerts again");
  assert.deepEqual(periods(takeBudgetAlerts(state, cost(totals(41, 101), totals(0, 0), 11 * DAY), { day: 40, week: 100 })), ["day:41/40"], "raising the budget arms it again");
});

test("a budget passed while the island cannot pop up waits and alerts once it can", () => {
  const state = emptyQuotaState();
  const budgets = { day: 20, week: 0 };
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(25, 25)), budgets, false), []);
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(26, 26)), budgets, false), []);
  assert.deepEqual(periods(takeBudgetAlerts(state, cost(totals(26, 26)), budgets, true)), ["day:26/20"]);
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(27, 27)), budgets, true), []);
});

test("budgets are off at zero and without a cost reading", () => {
  const state = emptyQuotaState();
  assert.deepEqual(takeBudgetAlerts(state, cost(totals(500, 900)), { day: 0, week: 0 }), []);
  assert.deepEqual(takeBudgetAlerts(state, null, { day: 1, week: 1 }), []);
  assert.deepEqual(takeBudgetAlerts(state, undefined, { day: 1, week: 1 }), []);
});

test("the budget alert names the period, the spend and the budget in both languages", () => {
  const alert = { kind: "budget", period: "week", spent: 123.456, budget: 100 };
  assert.deepEqual(quotaAlertText(alert, zhCN.quota), { label: "本周的 AI 花费约 $123，超过预算 $100", short: "$123" });
  assert.equal(quotaAlertText({ ...alert, period: "day", spent: 21.5, budget: 20 }, en.quota).label, "Today's AI spend is about $21.50, over the $20.00 budget");
  assert.equal(quotaAlertText({ kind: "low", agent: "codex", window: "sevenDay", used: 81.4, resetsAt: null }, zhCN.quota).short, "81%");
});

test("only Claude Code and Codex lines carry the spend estimate", () => {
  const usage = { updatedAt: null, fiveHour: { name: "", used: 10, resetsAt: null }, sevenDay: null, models: [], plan: null };
  const usages = { ...EMPTY_USAGES, claude: usage, codex: usage, others: { glm: usage }, cost: cost(totals(3, 4, 2), totals(0, 0)), readAt: 1 };
  const lines = usageLines(usages, DEFAULT_USAGE_VIEW);
  assert.deepEqual(lines.map((line) => [line.source, line.cost?.today ?? null]), [["claudeCode", 3], ["codex", null], ["glm", null]]);
});

test("saved budgets are whole dollars between zero and the cap", () => {
  assert.deepEqual([normalizeBudget(25), normalizeBudget(12.6), normalizeBudget(-3), normalizeBudget(1e9), normalizeBudget("20"), normalizeBudget(Number.NaN), normalizeBudget(undefined)], [25, 13, 0, 100_000, 0, 0, 0]);
});
