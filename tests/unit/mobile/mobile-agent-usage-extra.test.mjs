import assert from "node:assert/strict";
import test from "node:test";
import { normalizeUsageForPhone, usageDigest } from "../../../plugins/v3/official/mobile-bridge/src/agentUsage.ts";
import { withPendingApprovals } from "../../../plugins/v3/official/mobile-bridge/src/sessionCounts.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import {
  detectSessionQuotaStop,
  detectSessionStopNotice,
  formatCreditNumber,
  formatWalletAmount,
  isBalanceDepleted,
  readAgentUsage,
  windowLabelKey,
} from "../../../src/mobile/src/core/agentUsage.ts";
import { shouldShowHeaderQuotaBadge } from "../../../src/mobile/src/core/agentUsageExtra.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { failureReasonSummaryKey, resolveSessionErrorDisplay } from "../../../src/mobile/src/ui/session/failureReasonText.ts";
import { resolveSessionLive } from "../../../src/mobile/src/ui/session/sessionLiveState.ts";
import { providerName } from "../../../src/mobile/src/ui/agents.ts";

const HOUR = 60 * 60_000;
const DAY = 24 * HOUR;

test("mobile-bridge forwards new window providers and balance providers while dropping empty shells", () => {
  const now = 1_800_000_000_000;
  const answer = normalizeUsageForPhone(
    {
      claude: null,
      codex: null,
      extra: {
        antigravity: {
          updatedAt: now - 30_000,
          fiveHour: { name: "", used: 42, resetsAt: now + HOUR },
          sevenDay: null,
          models: [{ name: "3p5h", used: 84, resetsAt: now + HOUR }],
          plan: "AI Pro",
          source: "antigravity",
          error: null,
        },
        cursor: {
          updatedAt: now - 30_000,
          fiveHour: null,
          sevenDay: null,
          models: [{ name: "month", used: 61, resetsAt: now + DAY }],
          plan: "Pro",
          source: "cursor",
          error: null,
        },
        glm: {
          updatedAt: now - 30_000,
          fiveHour: { name: "", used: 50, resetsAt: now + HOUR },
          sevenDay: null,
          models: [{ name: "mcpMonth", used: 12, resetsAt: null }],
          plan: "GLM Coding Pro",
          source: "glm",
          error: null,
        },
        kimi: {
          updatedAt: now - 30_000,
          fiveHour: { name: "", used: 31, resetsAt: now + HOUR },
          sevenDay: null,
          models: [],
          plan: null,
          source: "kimi",
          error: null,
        },
        dsh: {
          updatedAt: now - 30_000,
          fiveHour: null,
          sevenDay: null,
          models: [],
          plan: null,
          source: "dshApi",
          error: null,
          balance: { available: true, wallets: [{ currency: "CNY", total: "18.50", toppedUp: "10.00", granted: "8.50" }] },
        },
        workbuddy: {
          updatedAt: now - 30_000,
          fiveHour: null,
          sevenDay: null,
          models: [],
          plan: "Pro",
          source: "workbuddy",
          error: null,
          balance: { credits: { today: 12.5, sevenDay: 42.75, total: 50, totalTokens: 14000, sessions: 2 } },
        },
        openrouter: {
          updatedAt: now - 30_000,
          fiveHour: null,
          sevenDay: null,
          models: [],
          plan: null,
          source: "api",
          error: null,
          balance: { available: false, wallets: [{ currency: "USD", total: "0.00" }] },
        },
        emptyBalance: {
          updatedAt: now,
          fiveHour: null,
          sevenDay: null,
          models: [],
          plan: null,
          source: "api",
          error: null,
          balance: { wallets: [] },
        },
      },
    },
    now,
  );

  assert.deepEqual(
    answer.agents.map((item) => item.provider),
    ["antigravity", "cursor", "glm", "kimiCode", "dsh", "workbuddy", "openrouter"],
  );
  assert.equal(answer.agents.find((item) => item.provider === "dsh")?.balance?.wallets?.[0]?.total, "18.50");
  assert.equal(answer.agents.find((item) => item.provider === "workbuddy")?.balance?.credits?.today, 12.5);
  assert.equal(answer.agents.find((item) => item.provider === "openrouter")?.balance?.available, false);

  const modified = {
    ...answer,
    agents: answer.agents.map((item) =>
      item.provider === "dsh"
        ? { ...item, balance: { available: true, wallets: [{ currency: "CNY", total: "15.00" }] } }
        : item,
    ),
  };
  assert.notEqual(usageDigest(answer), usageDigest(modified));
});

test("mobile-bridge withPendingApprovals preserves optional failureReason", () => {
  const result = withPendingApprovals(
    {
      sessions: [{ key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", phase: "failed", light: "failed", failureReason: "quota" }],
      others: [],
    },
    [],
  );
  assert.equal(result.sessions[0].failureReason, "quota");
});

test("phone usage helpers parse balances, format currencies and window labels, and prioritize failureReason", () => {
  const now = 1_800_000_000_000;
  const resetAt = now + 2 * HOUR;
  const parsed = readAgentUsage(
    {
      readAt: now,
      agents: [
        { provider: "dsh", updatedAt: now, fiveHour: null, sevenDay: null, balance: { available: false, wallets: [{ currency: "CNY", total: "0.00" }] } },
        { provider: "workbuddy", updatedAt: now, fiveHour: null, sevenDay: null, balance: { credits: { today: 5.5, sevenDay: 20, total: 80, totalTokens: 500, sessions: 1 } } },
        { provider: "empty", updatedAt: now, fiveHour: null, sevenDay: null, balance: { wallets: [] } },
      ],
    },
    now,
  );
  assert.deepEqual(parsed.agents.map((item) => item.provider), ["dsh", "workbuddy"]);
  assert.equal(isBalanceDepleted(parsed.agents[0]), true);
  assert.equal(isBalanceDepleted(parsed.agents[1]), false);
  assert.equal(formatWalletAmount("CNY", "18.50"), "¥18.50");
  assert.equal(formatWalletAmount("USD", "12.34"), "$12.34");
  assert.equal(formatWalletAmount("EUR", "9.00"), "EUR 9.00");
  assert.equal(formatCreditNumber(12.5), "12.5");
  assert.equal(windowLabelKey("3p5h"), "usageWindowThirdParty5h");
  assert.equal(windowLabelKey("cursorAuto"), "usageWindowCursorAuto");
  assert.equal(windowLabelKey("mcpMonth"), "usageWindowMcpMonth");
  assert.equal(windowLabelKey("month"), "usageWindowMonth");
  assert.equal(providerName("glm"), "GLM");
  assert.equal(providerName("openrouter"), "OpenRouter");

  const normalUsage = {
    provider: "claudeCode",
    updatedAt: now,
    fiveHour: { name: "5-hour", used: 50, resetsAt: resetAt },
    sevenDay: null,
  };
  const exhaustedUsage = {
    provider: "claudeCode",
    updatedAt: now,
    fiveHour: { name: "5-hour", used: 100, resetsAt: resetAt },
    sevenDay: null,
  };

  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "claudeCode", usage: normalUsage, failureReason: "quota", now }),
    { kind: "quota", provider: "claudeCode", resetsAt: resetAt, balanceDepleted: false, fromReason: true },
  );
  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "dsh", usage: parsed.agents[0], failureReason: "quota", now }),
    { kind: "quota", provider: "dsh", resetsAt: null, balanceDepleted: true, fromReason: true },
  );
  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "claudeCode", usage: normalUsage, failureReason: "rateLimit", now }),
    { kind: "rateLimit", provider: "claudeCode", resetsAt: resetAt, fromReason: true },
  );
  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "codex", usage: exhaustedUsage, failureReason: "network", now }),
    { kind: "network", provider: "codex", resetsAt: null, fromReason: true },
  );
  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "antigravity", usage: exhaustedUsage, failureReason: "stopped", now }),
    { kind: "stopped", provider: "antigravity", resetsAt: null, fromReason: true },
  );
  assert.equal(
    detectSessionStopNotice({ light: "failed", provider: "claudeCode", usage: exhaustedUsage, failureReason: "other", now }),
    null,
  );
  assert.equal(
    detectSessionQuotaStop({ light: "failed", provider: "claudeCode", usage: exhaustedUsage, failureReason: "network", now }),
    null,
  );
  assert.deepEqual(
    detectSessionStopNotice({ light: "failed", provider: "claudeCode", usage: exhaustedUsage, now }),
    { kind: "quota", provider: "claudeCode", resetsAt: resetAt, balanceDepleted: false, fromReason: false },
  );

  const liveFailed = resolveSessionLive({
    online: true,
    liveEntry: { light: "failed", failureReason: "network" },
    cachedEntry: null,
    fallbackLight: undefined,
  });
  assert.equal(liveFailed.failureReason, "network");
  const liveDone = resolveSessionLive({
    online: true,
    liveEntry: { light: "done", failureReason: "network" },
    cachedEntry: null,
    fallbackLight: undefined,
  });
  assert.equal(liveDone.failureReason, undefined);
});

test("fake desktop supports multi and reasons usage modes and strips failureReason on old scenario", async () => {
  const events = { appended: () => undefined, closed: () => undefined, todos: () => undefined, clipboardCaptured: () => undefined, clipboardChanged: () => undefined };
  const state = createState("normal", "Fake Mac");
  const handlers = createFakeHandlers(state, events);

  state.usageMode = "multi";
  const multi = await handlers["agents.usage"]({}, {});
  assert.deepEqual(
    multi.agents.map((item) => item.provider),
    ["claudeCode", "codex", "antigravity", "cursor", "glm", "kimiCode", "dsh", "workbuddy", "openrouter"],
  );

  state.usageMode = "reasons";
  const reasons = await handlers["agents.sessions"]({}, {});
  const byId = new Map(reasons.sessions.map((item) => [item.sessionId, item]));
  assert.equal(byId.get("s-quota")?.failureReason, "quota");
  assert.equal(byId.get("s-balance")?.failureReason, "quota");
  assert.equal(byId.get("s-ratelimit")?.failureReason, "rateLimit");
  assert.equal(byId.get("s-network")?.failureReason, "network");
  assert.equal(byId.get("s-stopped")?.failureReason, "stopped");

  const oldState = createState("old", "Old Mac");
  oldState.usageMode = "reasons";
  const oldHandlers = createFakeHandlers(oldState, events);
  const oldSessions = await oldHandlers["agents.sessions"]({}, {});
  assert.equal(oldSessions.sessions.some((item) => "failureReason" in item), false);
});

test("Q-96: DSH name, non-duplicate multi-computer hero copy, human failure summaries with collapsible raw detail, and header badge gating", () => {
  assert.equal(providerName("dsh"), "DeepSeek Harness");
  assert.notEqual(zh.settingsHeroComputers, zh.computersOnline);
  assert.notEqual(en.settingsHeroComputers, en.computersOnline);

  for (const reason of ["quota", "rateLimit", "network", "stopped", "other"]) {
    const key = failureReasonSummaryKey(reason);
    assert.ok(key, `expected summary key for ${reason}`);
    assert.ok(zh[key], `missing zh.${key}`);
    assert.ok(en[key], `missing en.${key}`);
  }
  assert.equal(failureReasonSummaryKey(undefined), null);
  assert.equal(failureReasonSummaryKey("unknown"), null);

  const withReason = resolveSessionErrorDisplay("5-hour usage limit reached", "quota");
  assert.equal(withReason.summaryKey, "failureSummaryQuota");
  assert.equal(withReason.detail, "5-hour usage limit reached");

  const withoutReason = resolveSessionErrorDisplay("custom raw error", undefined);
  assert.equal(withoutReason.summaryKey, null);
  assert.equal(withoutReason.rawText, "custom raw error");
  assert.equal(withoutReason.detail, null);

  const warnBadge = { level: "low", window: { name: "5-hour", used: 84, resetsAt: null } };
  const fullBadge = { level: "exhausted", window: { name: "5-hour", used: 100, resetsAt: null } };
  const quotaNotice = { kind: "quota", provider: "claudeCode", resetsAt: null, balanceDepleted: false, fromReason: true };
  assert.equal(shouldShowHeaderQuotaBadge(warnBadge, null), true);
  assert.equal(shouldShowHeaderQuotaBadge(fullBadge, null), true);
  assert.equal(shouldShowHeaderQuotaBadge(fullBadge, quotaNotice), false);
  assert.equal(shouldShowHeaderQuotaBadge(null, null), false);
});
