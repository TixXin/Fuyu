import assert from "node:assert/strict";
import test from "node:test";
import { emptyQuotaState, takeQuotaAlerts } from "../../../src/desktop/ui/features/agent-status/quotaAlerts.ts";

const NOW = 1_000_000_000;
const usage = (fiveHour, sevenDay = null) => ({
  updatedAt: NOW,
  fiveHour: fiveHour === null ? null : { name: "", used: fiveHour, resetsAt: null },
  sevenDay: sevenDay === null ? null : { name: "", used: sevenDay, resetsAt: null },
  models: [],
  plan: null,
});
const read = (claude, codex = null) => ({ claude, codex, readAt: NOW });
const kinds = (alerts) => alerts.map((alert) => `${alert.kind}:${alert.agent}:${alert.window}`);

test("usage alerts once on reaching the level, and once when it resets", () => {
  const state = emptyQuotaState();
  assert.deepEqual(takeQuotaAlerts(state, read(usage(40)), 80, NOW), []);
  assert.deepEqual(kinds(takeQuotaAlerts(state, read(usage(82)), 80, NOW)), ["low:claude:fiveHour"]);
  assert.deepEqual(takeQuotaAlerts(state, read(usage(90)), 80, NOW), [], "no second alert while it stays high");
  assert.deepEqual(takeQuotaAlerts(state, read(usage(70)), 80, NOW), [], "a rolling window easing off is no reset");
  assert.deepEqual(takeQuotaAlerts(state, read(usage(85)), 80, NOW), [], "and climbing back is no new alert");
  assert.deepEqual(kinds(takeQuotaAlerts(state, read(usage(3)), 80, NOW)), ["reset:claude:fiveHour"]);
  assert.deepEqual(kinds(takeQuotaAlerts(state, read(usage(81)), 80, NOW)), ["low:claude:fiveHour"]);
});

test("usage already high when the island starts is noted silently, but its reset still alerts", () => {
  const state = emptyQuotaState();
  assert.deepEqual(takeQuotaAlerts(state, read(usage(95), usage(null, 88)), 80, NOW), []);
  assert.deepEqual(kinds(takeQuotaAlerts(state, read(usage(2), usage(null, 88)), 80, NOW)), ["reset:claude:fiveHour"]);
});

test("off, stale or missing usage changes nothing; Codex counts too", () => {
  const state = emptyQuotaState();
  takeQuotaAlerts(state, read(usage(10), usage(10, 10)), 80, NOW);
  assert.deepEqual(takeQuotaAlerts(state, read(usage(99)), 0, NOW), []);
  const stale = { ...usage(99), updatedAt: NOW - 60 * 60_000 };
  assert.deepEqual(takeQuotaAlerts(state, read(stale), 80, NOW), []);
  assert.deepEqual(takeQuotaAlerts(state, read(null), 80, NOW), []);
  assert.deepEqual(kinds(takeQuotaAlerts(state, read(null, usage(10, 91)), 80, NOW)), ["low:codex:sevenDay"]);
});

test("Antigravity Gemini and 3P model windows alert on low and reset", () => {
  const state = emptyQuotaState();
  const agy = (fiveHour, thirdParty5h) => ({
    updatedAt: NOW,
    fiveHour: { name: "", used: fiveHour, resetsAt: null },
    sevenDay: null,
    models: [{ name: "3p5h", used: thirdParty5h, resetsAt: null }],
    plan: null,
  });
  const withAgy = (entry) => ({ claude: null, codex: null, others: { antigravity: entry }, credits: {}, readAt: NOW });
  assert.deepEqual(takeQuotaAlerts(state, withAgy(agy(20, 30)), 80, NOW), []);
  assert.deepEqual(kinds(takeQuotaAlerts(state, withAgy(agy(85, 92)), 80, NOW)), [
    "low:antigravity:fiveHour",
    "low:antigravity:3p5h",
  ]);
  assert.deepEqual(kinds(takeQuotaAlerts(state, withAgy(agy(5, 92)), 80, NOW)), ["reset:antigravity:fiveHour"]);
  assert.deepEqual(kinds(takeQuotaAlerts(state, withAgy(agy(5, 0)), 80, NOW)), ["reset:antigravity:3p5h"]);
});
