import assert from "node:assert/strict";
import test from "node:test";
import { quotaAlertText } from "../../../src/desktop/ui/features/agent-status/quotaAlerts.ts";
import {
  collectPersonalCredits,
  creditAdviceBanners,
  takeExpiringCreditAlerts,
} from "../../../src/desktop/ui/features/agent-status/reset-feed/creditAdvisor.ts";
import {
  confirmWindowReset,
  detectEarlyResets,
  emptyEarlyResetState,
  hasWindowSub,
  normalizeWindowSubs,
  subscribableWindows,
  takeDueWindowSubs,
  toggleWindowSub,
} from "../../../src/desktop/ui/features/agent-status/reset-feed/windowSubs.ts";
import { en as agentEn, zhCN as agentZh } from "../../../src/desktop/ui/i18n/sections/agent.ts";

const NOW = 1_796_828_400_000;

const makeUsage = (patch = {}) => ({
  updatedAt: NOW,
  fiveHour: { name: "", used: 45, resetsAt: NOW + 2 * 3_600_000 },
  sevenDay: { name: "", used: 70, resetsAt: NOW + 3 * 86_400_000 },
  models: [],
  plan: "Pro",
  ...patch,
});

test("window subscriptions normalize, toggle, filter hidden providers, and fire after 15s grace", () => {
  const usages = {
    claude: makeUsage(),
    codex: makeUsage({ fiveHour: { name: "", used: 20, resetsAt: NOW - 10_000 }, sevenDay: { name: "", used: 80, resetsAt: NOW + 4 * 3_600_000 } }),
    others: {
      antigravity: makeUsage({
        fiveHour: null,
        sevenDay: null,
        models: [{ name: "3p5h", used: 65, resetsAt: NOW + 50 * 60_000 }],
      }),
    },
    credits: {},
    readAt: NOW,
  };
  const visible = subscribableWindows(usages, ["claudeCode"], NOW);
  assert.deepEqual(
    visible.map((item) => `${item.agent}:${item.window}`),
    ["codex:sevenDay", "antigravity:3p5h"],
  );

  let subs = normalizeWindowSubs([
    { agent: "bad", window: "fiveHour", resetsAt: NOW + 60_000 },
    { agent: "claude", window: "fiveHour", resetsAt: NOW + 60_000, createdAt: NOW },
    { agent: "claude", window: "fiveHour", resetsAt: NOW + 120_000, createdAt: NOW },
  ]);
  assert.equal(subs.length, 1);
  assert.equal(hasWindowSub(subs, "claude", "fiveHour"), true);

  subs = toggleWindowSub(subs, { agent: "codex", window: "sevenDay", resetsAt: NOW + 30_000 }, NOW);
  assert.equal(subs.length, 2);

  const beforeGrace = takeDueWindowSubs(subs, NOW + 40_000);
  assert.equal(beforeGrace.due.length, 0);
  assert.equal(beforeGrace.remaining.length, 2);

  const afterGrace = takeDueWindowSubs(subs, NOW + 46_000);
  assert.deepEqual(afterGrace.due.map((item) => item.agent), ["codex"]);
  assert.deepEqual(afterGrace.remaining.map((item) => item.agent), ["claude"]);

  const pruned = takeDueWindowSubs(subs, NOW + 26 * 3_600_000);
  assert.equal(pruned.due.length, 0);
  assert.equal(pruned.remaining.length, 0);

  subs = toggleWindowSub(subs, { agent: "claude", window: "fiveHour", resetsAt: NOW + 60_000 }, NOW);
  assert.equal(hasWindowSub(subs, "claude", "fiveHour"), false);
});

test("confirmWindowReset distinguishes confirmed reset from stale or offline fallback", () => {
  const sub = { agent: "claude", window: "fiveHour", resetsAt: NOW, createdAt: NOW - 3_600_000 };
  assert.equal(confirmWindowReset(sub, null, NOW + 20_000), "estimated");
  assert.equal(confirmWindowReset(sub, makeUsage({ updatedAt: NOW - 5_000 }), NOW + 20_000), "estimated");
  assert.equal(
    confirmWindowReset(
      sub,
      makeUsage({ updatedAt: NOW + 18_000, fiveHour: { name: "", used: 42, resetsAt: NOW } }),
      NOW + 20_000,
    ),
    "estimated",
  );
  assert.equal(
    confirmWindowReset(
      sub,
      makeUsage({ updatedAt: NOW + 18_000, fiveHour: { name: "", used: 0, resetsAt: NOW + 5 * 3_600_000 } }),
      NOW + 20_000,
    ),
    "confirmed",
  );

  const zhEstimated = quotaAlertText({ kind: "reset", agent: "claude", window: "fiveHour", used: 0, resetsAt: NOW, estimated: true }, agentZh.quota);
  const enEstimated = quotaAlertText({ kind: "reset", agent: "claude", window: "fiveHour", used: 0, resetsAt: NOW, estimated: true }, agentEn.quota);
  assert.equal(zhEstimated.label, "Claude 5 小时已到预计重置时间");
  assert.equal(enEstimated.label, "Claude 5-hour scheduled reset reached");
});

test("detectEarlyResets requires 60s double-read confirmation and cancels transient dips", () => {
  const state = emptyEarlyResetState();
  const initialResetsAt = NOW + 3 * 3_600_000;
  const wrap = (used, resetsAt, at) => ({
    claude: makeUsage({ updatedAt: at, fiveHour: { name: "", used, resetsAt } }),
    codex: null,
    others: {},
    credits: {},
    readAt: at,
  });

  assert.deepEqual(detectEarlyResets(state, wrap(48, initialResetsAt, NOW), NOW), []);
  assert.deepEqual(detectEarlyResets(state, wrap(2, NOW + 5 * 3_600_000, NOW + 30_000), NOW + 30_000), []);
  assert.deepEqual(detectEarlyResets(state, wrap(48, initialResetsAt, NOW + 60_000), NOW + 60_000), []);

  assert.deepEqual(detectEarlyResets(state, wrap(1, NOW + 5 * 3_600_000, NOW + 90_000), NOW + 90_000), []);
  assert.deepEqual(detectEarlyResets(state, wrap(1, NOW + 5 * 3_600_000, NOW + 120_000), NOW + 120_000), []);
  const confirmed = detectEarlyResets(state, wrap(2, NOW + 5 * 3_600_000, NOW + 150_000), NOW + 150_000);
  assert.deepEqual(confirmed.map((item) => `${item.kind}:${item.agent}:${item.window}`), ["reset:claude:fiveHour"]);
});

test("personal reset credits fire tightest expiry bucket once and advise holding cards before scheduled resets", () => {
  const usages = {
    claude: makeUsage({
      resetCredits: [
        { id: "grant-1", remaining: 1, total: 1, expiresAt: NOW + 20 * 3_600_000, redeemUrl: "https://clau.de/reset" },
        { id: "spent", remaining: 0, total: 1, expiresAt: NOW + 10 * 3_600_000, redeemUrl: "https://clau.de/reset" },
      ],
    }),
    codex: makeUsage({
      resetCredits: [
        { id: "crd-9", remaining: 2, total: 2, expiresAt: NOW + 10 * 86_400_000, redeemUrl: "https://chatgpt.com/codex/settings/usage" },
      ],
    }),
    others: {},
    credits: {},
    readAt: NOW,
  };

  assert.equal(collectPersonalCredits(usages, [], NOW).length, 2);

  const first = takeExpiringCreditAlerts(usages, new Set(), [], NOW);
  assert.deepEqual(first.events.map((item) => item.id), ["credit-expiring:claude:grant-1:24h"]);
  assert.ok(first.nextFiredIds.includes("credit-expiring:claude:grant-1:72h"));
  assert.ok(first.nextFiredIds.includes("credit-expiring:claude:grant-1:24h"));

  const repeat = takeExpiringCreditAlerts(usages, new Set(first.nextFiredIds), [], NOW + 60_000);
  assert.equal(repeat.events.length, 0);

  const oneHourLeft = takeExpiringCreditAlerts(usages, new Set(first.nextFiredIds), [], NOW + 19.5 * 3_600_000);
  assert.deepEqual(oneHourLeft.events.map((item) => item.id), ["credit-expiring:claude:grant-1:1h"]);

  const snapshot = {
    events: [
      {
        id: "codex:sched:1",
        provider: "codex",
        kind: "globalResetScheduled",
        confidence: "confirmed",
        announcedAt: NOW - 10 * 60_000,
        effectiveAt: NOW + 45 * 60_000,
        expiresAt: null,
        plans: ["all"],
        models: ["all"],
        title: "Codex scheduled reset",
        summary: "Reset in 45m",
        sourceUrl: "https://x.com/OpenAIDevs/status/1",
        redeemUrl: null,
        sourceAuthor: "OpenAIDevs",
        sourceName: "allresets.com",
        leadMinutes: null,
      },
    ],
    checkedAt: NOW,
    lastOkAt: NOW,
    source: "allresets.com",
    error: null,
  };
  const banners = creditAdviceBanners(usages, snapshot, [], NOW);
  assert.deepEqual(
    banners.map((item) => `${item.kind}:${item.provider}:${item.remaining}`),
    ["personalExpiring:claude:1", "holdCard:codex:2"],
  );
  assert.equal(banners[0].url, "https://clau.de/reset");
  assert.equal(banners[1].url, "https://x.com/OpenAIDevs/status/1");
});
