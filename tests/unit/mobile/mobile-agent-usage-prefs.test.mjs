import assert from "node:assert/strict";
import test from "node:test";
import { createQuotaAlertTracker, readUsageForPhone } from "../../../plugins/v3/official/mobile-bridge/src/agentUsage.ts";
import { quotaAlertNotice } from "../../../plugins/v3/official/mobile-bridge/src/pushText.ts";
import {
  detectSessionQuotaStop,
  formatWalletAmount,
  hasExhaustedModelWindow,
  planLabelKey,
  readAgentUsage,
  shownUsagePercent,
  staleReasonLabelKey,
  tightestUsageWindow,
  usageErrorLabelKey,
  windowLabelKey,
} from "../../../src/mobile/src/core/agentUsage.ts";
import {
  DEFAULT_MOBILE_USAGE_PREFS,
  normalizeMobileUsagePrefs,
  pruneUsageDesktopPref,
  resetUsagePrefsForDesktop,
  resolveVisibleUsageAgents,
  toggleUsagePinPref,
  toggleUsageProviderPref,
} from "../../../src/mobile/src/core/usagePrefsModel.ts";

const HOUR = 60 * 60_000;
const DAY = 24 * HOUR;

test("mobile-bridge forwards refresh, desktop usage prefs, actionable errors, and window-specific push titles", async () => {
  const now = 1_800_000_000_000;
  const resetAt = now + 2 * HOUR;
  const calls = [];
  const bridgeAnswer = await readUsageForPhone(
    {
      usage: async (params) => {
        calls.push(params ?? null);
        return {
          claude: {
            updatedAt: now - 10_000,
            fiveHour: { name: "", used: 12, resetsAt: resetAt },
            sevenDay: { name: "", used: 88, resetsAt: now + 5 * DAY },
            models: [],
            plan: null,
            source: "api",
            error: null,
          },
          codex: null,
          extra: {
            antigravity: {
              updatedAt: now - 10_000,
              fiveHour: { name: "gemini5h", used: 7, resetsAt: resetAt },
              sevenDay: { name: "gemini7d", used: 95, resetsAt: now + 2 * DAY },
              models: [{ name: "3p7d", used: 100, resetsAt: now + 2 * DAY }],
              plan: "Google AI Ultra",
              source: "antigravity",
              error: null,
            },
            cursor: {
              updatedAt: null,
              fiveHour: null,
              sevenDay: null,
              models: [],
              plan: null,
              source: "cursor",
              error: "loginRequired",
            },
            glm: {
              updatedAt: null,
              fiveHour: null,
              sevenDay: null,
              models: [],
              plan: null,
              source: "glm",
              error: "noCredentials",
            },
          },
          prefs: { warnPercent: 85, show: "remaining", hidden: ["workbuddy"] },
        };
      },
    },
    () => now,
    { refresh: true },
  );

  assert.deepEqual(calls, [{ refresh: true }]);
  assert.deepEqual(bridgeAnswer.prefs, { warnPercent: 85, show: "remaining", hidden: ["workbuddy"] });
  assert.deepEqual(
    bridgeAnswer.agents.map((item) => item.provider),
    ["claudeCode", "antigravity", "cursor"],
  );
  assert.equal(bridgeAnswer.agents.find((item) => item.provider === "cursor")?.error, "loginRequired");

  const tracker = createQuotaAlertTracker();
  tracker.evaluate(
    {
      agents: [{ provider: "claudeCode", updatedAt: now, fiveHour: { name: "", used: 20, resetsAt: resetAt }, sevenDay: null }],
      readAt: now,
      prefs: { warnPercent: 85, show: "used" },
    },
    { seedOnly: true },
  );
  const belowThreshold = tracker.evaluate({
    agents: [{ provider: "claudeCode", updatedAt: now + 1000, fiveHour: { name: "", used: 82, resetsAt: resetAt }, sevenDay: null }],
    readAt: now + 1000,
    prefs: { warnPercent: 85, show: "used" },
  });
  assert.equal(belowThreshold.length, 0);
  const aboveThreshold = tracker.evaluate({
    agents: [{ provider: "claudeCode", updatedAt: now + 2000, fiveHour: { name: "", used: 86, resetsAt: resetAt }, sevenDay: null }],
    readAt: now + 2000,
    prefs: { warnPercent: 85, show: "used" },
  });
  assert.equal(aboveThreshold.length, 1);
  assert.equal(aboveThreshold[0].level, "low");

  const agPushZh = quotaAlertNotice(
    { provider: "antigravity", level: "exhausted", window: "model", windowName: "3p7d", used: 100, resetsAt: resetAt, at: now },
    "Mac",
    "zh",
    null,
    now,
  );
  assert.ok(agPushZh.title.includes("Antigravity 额度用完"));
  assert.ok(agPushZh.body.includes("Claude / GPT · 每周额度用完"));
  const agPushEn = quotaAlertNotice(
    { provider: "antigravity", level: "exhausted", window: "model", windowName: "3p7d", used: 100, resetsAt: resetAt, at: now },
    "Mac",
    "en",
    null,
    now,
  );
  assert.ok(agPushEn.title.includes("Antigravity quota reached"));
  assert.ok(agPushEn.body.includes("Claude / GPT 7d quota reached"));
});

test("mobile usage prioritizes primary windows, localizes WorkBuddy plans and Gemini labels, and persists optional agent selection", () => {
  const now = 1_800_000_000_000;
  const resetAt = now + 2 * HOUR;
  const parsed = readAgentUsage(
    {
      readAt: now,
      prefs: { warnPercent: 85, show: "remaining", hidden: ["cursor"] },
      agents: [
        {
          provider: "claudeCode",
          updatedAt: now - 10_000,
          fiveHour: { name: "", used: 12, resetsAt: resetAt },
          sevenDay: { name: "", used: 3, resetsAt: now + 5 * DAY },
        },
        {
          provider: "antigravity",
          updatedAt: now - 10_000,
          plan: "Google AI Ultra",
          fiveHour: { name: "gemini5h", used: 7, resetsAt: resetAt },
          sevenDay: { name: "gemini7d", used: 95, resetsAt: now + 2 * DAY },
          models: [{ name: "3p7d", used: 100, resetsAt: now + 2 * DAY }],
        },
        {
          provider: "cursor",
          updatedAt: null,
          fiveHour: null,
          sevenDay: null,
          error: "loginRequired",
        },
        {
          provider: "workbuddy",
          updatedAt: now,
          fiveHour: null,
          sevenDay: null,
          plan: "free",
          balance: { credits: { today: 0, sevenDay: 0, total: 0, totalTokens: 0, sessions: 1 } },
        },
      ],
    },
    now,
  );

  const agItem = parsed.agents.find((item) => item.provider === "antigravity");
  const agTop = tightestUsageWindow(agItem, 85, now);
  assert.equal(agTop?.kind, "sevenDay");
  assert.equal(agTop?.used, 95);
  assert.equal(agTop?.level, "warn");
  assert.equal(hasExhaustedModelWindow(agItem, 85, now), true);
  assert.equal(detectSessionQuotaStop({ light: "failed", provider: "antigravity", usage: agItem, now }), null);

  assert.equal(windowLabelKey("gemini5h"), "usageWindowGemini5h");
  assert.equal(windowLabelKey("gemini7d"), "usageWindowGemini7d");
  assert.equal(windowLabelKey("day"), "usageWindowDay");
  assert.equal(planLabelKey("workbuddy", "free"), "usagePlanFree");
  assert.equal(planLabelKey("workbuddy", "pro_trial"), "usagePlanProTrial");
  assert.equal(planLabelKey("codex", "free"), null);
  assert.equal(usageErrorLabelKey("loginRequired"), "usageErrorLoginRequired");
  assert.equal(formatWalletAmount("CNY", "53.5299"), "¥53.52");
  assert.equal(shownUsagePercent(12, "remaining"), 88);

  const defaultResolved = resolveVisibleUsageAgents(parsed.agents, DEFAULT_MOBILE_USAGE_PREFS, parsed.prefs);
  assert.deepEqual(
    defaultResolved.visible.map((item) => item.provider),
    ["claudeCode", "antigravity"],
  );
  assert.equal(defaultResolved.hiddenCount, 2);
  assert.equal(defaultResolved.showMode, "remaining");

  const enabledWorkbuddy = toggleUsageProviderPref(DEFAULT_MOBILE_USAGE_PREFS, "workbuddy", parsed.agents, parsed.prefs);
  assert.equal(enabledWorkbuddy.customized, true);
  const customResolved = resolveVisibleUsageAgents(parsed.agents, enabledWorkbuddy, parsed.prefs);
  assert.deepEqual(
    customResolved.visible.map((item) => item.provider),
    ["claudeCode", "antigravity", "workbuddy"],
  );

  const hidClaude = toggleUsageProviderPref(enabledWorkbuddy, "claudeCode", parsed.agents, parsed.prefs);
  const hidResolved = resolveVisibleUsageAgents(parsed.agents, { ...hidClaude, show: "used" }, parsed.prefs);
  assert.deepEqual(
    hidResolved.visible.map((item) => item.provider),
    ["antigravity", "workbuddy"],
  );
  assert.equal(hidResolved.showMode, "used");
  assert.deepEqual(normalizeMobileUsagePrefs({ customized: true, hidden: ["claude", "claudeCode"], show: "remaining" }), {
    customized: true,
    hidden: ["claudeCode"],
    pinned: [],
    show: "remaining",
    sort: "default",
    byDesktop: {},
  });
});

test("bridge emits staleReason for Codex local-only and hud/statusline sources", async () => {
  const now = 1_800_000_000_000;
  const staleAt = now - 40 * 60_000;
  const answer = await readUsageForPhone(
    {
      usage: async () => ({
        claude: {
          updatedAt: staleAt,
          fiveHour: { name: "", used: 10, resetsAt: now + HOUR },
          sevenDay: null,
          models: [],
          plan: null,
          source: "hud",
          error: null,
        },
        codex: {
          updatedAt: staleAt,
          fiveHour: null,
          sevenDay: { name: "", used: 6, resetsAt: now + 5 * DAY },
          models: [],
          plan: "Go",
          source: "codex",
          error: null,
        },
        prefs: { warnPercent: 80, show: "used", codexOfficialUsage: false },
      }),
    },
    () => now,
  );

  assert.equal(answer.prefs?.codexOfficialUsage, false);
  const parsed = readAgentUsage(answer, now);
  const claude = parsed.agents.find((item) => item.provider === "claudeCode");
  const codex = parsed.agents.find((item) => item.provider === "codex");
  assert.equal(claude?.stale, true);
  assert.equal(claude?.staleReason, "hud");
  assert.equal(codex?.stale, true);
  assert.equal(codex?.staleReason, "codexLocalOnly");
  assert.equal(staleReasonLabelKey(codex?.staleReason), "usageStaleCodexLocalOnly");
  assert.equal(staleReasonLabelKey(claude?.staleReason), "usageStaleHud");
  assert.equal(staleReasonLabelKey("statusline"), "usageStaleStatusline");
  assert.equal(staleReasonLabelKey(undefined), "usageStaleHint");
});

test("multi-desktop usage prefs isolate hidden and pinned agents and support tightest sorting", () => {
  const now = 1_800_000_000_000;
  const resetAt = now + 2 * HOUR;
  const agents = [
    {
      provider: "claudeCode",
      updatedAt: now,
      fiveHour: { name: "", used: 12, resetsAt: resetAt },
      sevenDay: null,
    },
    {
      provider: "codex",
      updatedAt: now,
      fiveHour: { name: "", used: 86, resetsAt: resetAt },
      sevenDay: null,
    },
    {
      provider: "antigravity",
      updatedAt: now,
      fiveHour: { name: "gemini5h", used: 50, resetsAt: resetAt },
      sevenDay: null,
      models: [{ name: "3p7d", used: 100, resetsAt: resetAt }],
    },
    {
      provider: "dsh",
      updatedAt: now,
      fiveHour: null,
      sevenDay: null,
      balance: { available: false, wallets: [{ currency: "CNY", total: "0.00" }] },
    },
  ];

  let prefs = toggleUsageProviderPref(DEFAULT_MOBILE_USAGE_PREFS, "codex", agents, undefined, "mac-1");
  prefs = toggleUsagePinPref(prefs, "claudeCode", agents, undefined, "mac-1");
  prefs = { ...prefs, sort: "tightest" };

  const macResolved = resolveVisibleUsageAgents(agents, prefs, undefined, { desktopId: "mac-1", now });
  assert.deepEqual(
    macResolved.visible.map((item) => item.provider),
    ["claudeCode", "dsh", "antigravity"],
  );
  assert.equal(macResolved.pinnedSet.has("claudeCode"), true);

  const winResolved = resolveVisibleUsageAgents(agents, prefs, undefined, { desktopId: "win-2", now });
  assert.deepEqual(
    winResolved.visible.map((item) => item.provider),
    ["dsh", "antigravity", "codex", "claudeCode"],
  );
  assert.equal(winResolved.pinnedSet.size, 0);

  const unpinnedMac = toggleUsagePinPref(prefs, "claudeCode", agents, undefined, "mac-1");
  assert.equal(resolveVisibleUsageAgents(agents, unpinnedMac, undefined, { desktopId: "mac-1", now }).pinnedSet.size, 0);

  const pinnedHidden = toggleUsagePinPref(prefs, "codex", agents, undefined, "mac-1");
  assert.deepEqual(
    resolveVisibleUsageAgents(agents, pinnedHidden, undefined, { desktopId: "mac-1", now }).visible.map((item) => item.provider),
    ["claudeCode", "codex", "dsh", "antigravity"],
  );

  const resetMac = resetUsagePrefsForDesktop(prefs, "mac-1");
  assert.equal(resetMac.sort, "default");
  assert.equal(Object.prototype.hasOwnProperty.call(resetMac.byDesktop, "mac-1"), false);

  const pruned = pruneUsageDesktopPref(prefs, "mac-1");
  assert.equal(Object.prototype.hasOwnProperty.call(pruned.byDesktop, "mac-1"), false);
});
